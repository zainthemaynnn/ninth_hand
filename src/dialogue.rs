//! Dialogue box and typewriter-style text playback.

use std::{collections::HashSet, ops::Range};

use bevy::{
    asset::AssetApp,
    camera::{RenderTarget, visibility::RenderLayers},
    prelude::*,
    render::render_resource::TextureFormat,
    ui::FocusPolicy,
};
use rand::RngExt;

const PORTRAIT_RENDER_LAYER: usize = 7;
const PORTRAIT_SIZE: u32 = 256;

#[derive(Resource)]
struct DialoguePortraitImage(Handle<Image>);

#[derive(Resource, Default)]
struct DialoguePortraitState {
    target: Option<Entity>,
    camera: Option<Entity>,
}

#[derive(Component)]
struct DialoguePortraitSubject;

#[derive(Component)]
struct DialoguePortraitCamera(Entity);

#[derive(Component)]
struct OriginalRenderLayers {
    owner: Entity,
    layers: Option<RenderLayers>,
}

#[derive(Component, Clone)]
struct DialoguePitchRange(Range<f32>);

pub struct DialoguePlugin;

impl Plugin for DialoguePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StopChars>()
            .init_resource::<DialoguePortraitState>()
            .init_asset::<Dialogue>()
            .add_message::<DialogueEvent>()
            .add_systems(Startup, init_dialogue_box)
            .add_systems(Update, (prepare_dialogue_block, speak_dialogue).chain())
            .add_systems(Update, (apply_portrait_layers, track_portrait_camera));
    }
}

/// Procedurally iterates the characters in a block of dialogue.
///
/// Characters in `StopChars` momentarily pause dialogue when followed by whitespace.
#[derive(Component)]
pub struct TextMotor {
    /// Characters per second.
    pub cps: f32,
    /// Delay after punctuation, in seconds.
    pub stop_delay: f32,
    /// Characters remaining in the current dialogue block.
    pub chars: std::vec::IntoIter<char>,
    /// Sound blip played as characters appear.
    pub blip: Handle<AudioSource>,
    /// Whether blips may overlap instead of cutting off the previous blip.
    pub overlap: bool,
    /// Minimum time in seconds between blips.
    pub time_debounce: f32,
    /// Time elapsed since the last blip.
    pub time_since_blip: f32,
    /// Accumulated time without writing a character.
    pub acc: f32,
    /// Most recently pushed character.
    pub latest_char: char,
    /// Whether to write the next character without waiting.
    pub skip: bool,
    /// Whether all characters in this line have been displayed.
    pub finished: bool,
}

/// Characters followed by whitespace pause dialogue briefly.
#[derive(Resource)]
pub struct StopChars(pub HashSet<char>);

impl Default for StopChars {
    fn default() -> Self {
        Self(HashSet::from(['.', ',', ';', ':', '!', '?']))
    }
}

#[derive(Component)]
pub struct DialogueWindow;

#[derive(Component)]
pub struct DialogueText;

pub fn init_dialogue_box(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let portrait_image = images.add(Image::new_target_texture(
        PORTRAIT_SIZE,
        PORTRAIT_SIZE,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    ));
    commands.insert_resource(DialoguePortraitImage(portrait_image.clone()));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Row,
                bottom: Val::Px(0.0),
                right: Val::Px(0.0),
                padding: UiRect::all(Val::Px(8.0)),
                width: Val::Percent(100.0),
                height: Val::Px(200.0),
                column_gap: Val::Px(8.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(0.5)),
            FocusPolicy::Block,
            GlobalZIndex(1000),
            DialogueWindow,
        ))
        .with_children(|parent| {
            parent.spawn((
                Node {
                    width: Val::Px(184.0),
                    height: Val::Percent(100.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                ImageNode::new(portrait_image),
            ));
            parent
                .spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        height: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(16.0)),
                        ..default()
                    },
                    BackgroundColor(Color::BLACK.with_alpha(0.5)),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        Text::default(),
                        TextLayout::default(),
                        DialogueText,
                    ));
                });
        });
}

#[derive(Asset, Clone, TypePath)]
pub struct Dialogue {
    pub text: String,
    pub blip: Handle<AudioSource>,
    /// Playback speed range sampled independently for every blip.
    pub pitch_range: Range<f32>,
    pub font: Handle<Font>,
    pub cps: f32,
    pub stop_delay: f32,
    pub overlap: bool,
    pub time_debounce: f32,
    pub next: DialogueNext,
}

impl Default for Dialogue {
    fn default() -> Self {
        Self {
            text: String::default(),
            blip: Handle::default(),
            pitch_range: 0.5..1.5,
            font: Handle::default(),
            cps: 0.0,
            stop_delay: 0.0,
            overlap: false,
            time_debounce: 0.0,
            next: DialogueNext::Finish,
        }
    }
}

#[derive(Component, Default, Clone)]
pub enum DialogueNext {
    /// Another block of text to continue with.
    Continue(String),
    /// End dialogue.
    #[default]
    Finish,
}

#[derive(Message)]
pub enum DialogueEvent {
    Say {
        dialogue: Handle<Dialogue>,
        portrait: Entity,
    },
    Finish,
}

fn prepare_dialogue_block(
    mut commands: Commands,
    dialogue_assets: Res<Assets<Dialogue>>,
    mut text_query: Query<(Entity, &mut Text, &mut TextFont), With<DialogueText>>,
    mut window_query: Query<&mut Node, With<DialogueWindow>>,
    portrait_image: Res<DialoguePortraitImage>,
    mut portrait_state: ResMut<DialoguePortraitState>,
    original_layers_query: Query<(Entity, &OriginalRenderLayers)>,
    mut events: MessageReader<DialogueEvent>,
) {
    let Ok((e_text, mut text, mut text_font)) = text_query.single_mut() else {
        return;
    };
    let Ok(mut window) = window_query.single_mut() else {
        return;
    };

    for event in events.read() {
        match event {
            DialogueEvent::Say {
                dialogue: dialogue_handle,
                portrait,
            } => {
                let Some(dialogue) = dialogue_assets.get(dialogue_handle) else {
                    warn!("dialogue asset {dialogue_handle:?} is not loaded");
                    continue;
                };

                text.0.clear();
                text_font.font = FontSource::from(dialogue.font.clone());
                window.display = Display::Flex;

                clear_portrait(&mut commands, &mut portrait_state, &original_layers_query);
                commands.entity(*portrait).insert(DialoguePortraitSubject);
                let camera = commands
                    .spawn((
                        Camera3d::default(),
                        Camera {
                            order: -1,
                            clear_color: Color::srgb(0.025, 0.025, 0.035).into(),
                            ..default()
                        },
                        RenderTarget::Image(portrait_image.0.clone().into()),
                        RenderLayers::layer(PORTRAIT_RENDER_LAYER),
                        DialoguePortraitCamera(*portrait),
                        PointLight {
                            intensity: 50_000.0,
                            range: 12.0,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::IDENTITY,
                    ))
                    .id();
                portrait_state.target = Some(*portrait);
                portrait_state.camera = Some(camera);

                let cps = if dialogue.cps.is_finite() && dialogue.cps > 0.0 {
                    dialogue.cps
                } else {
                    30.0
                };

                commands.entity(e_text).insert((
                    TextMotor {
                        cps,
                        stop_delay: dialogue.stop_delay.max(0.0),
                        chars: dialogue.text.chars().collect::<Vec<_>>().into_iter(),
                        blip: dialogue.blip.clone(),
                        overlap: dialogue.overlap,
                        time_debounce: if dialogue.time_debounce.is_finite() {
                            dialogue.time_debounce.max(0.0)
                        } else {
                            0.0
                        },
                        time_since_blip: 0.0,
                        acc: 0.0,
                        latest_char: '\n',
                        skip: false,
                        finished: false,
                    },
                    DialoguePitchRange(dialogue.pitch_range.clone()),
                    dialogue.next.clone(),
                ));
            }
            DialogueEvent::Finish => {
                window.display = Display::None;
                text.0.clear();
                clear_portrait(&mut commands, &mut portrait_state, &original_layers_query);
                commands
                    .entity(e_text)
                    .remove::<(TextMotor, DialogueNext, DialoguePitchRange)>();
            }
        }
    }
}

fn clear_portrait(
    commands: &mut Commands,
    state: &mut DialoguePortraitState,
    original_layers: &Query<(Entity, &OriginalRenderLayers)>,
) {
    if let Some(camera) = state.camera.take() {
        commands.entity(camera).despawn();
    }
    if let Some(target) = state.target.take() {
        commands.entity(target).remove::<DialoguePortraitSubject>();
        for (entity, original) in original_layers
            .iter()
            .filter(|(_, value)| value.owner == target)
        {
            if let Some(layers) = &original.layers {
                commands.entity(entity).insert(layers.clone());
            } else {
                commands.entity(entity).remove::<RenderLayers>();
            }
            commands.entity(entity).remove::<OriginalRenderLayers>();
        }
    }
}

fn apply_portrait_layers(
    mut commands: Commands,
    subjects: Query<Entity, With<DialoguePortraitSubject>>,
    children: Query<&Children>,
    layers: Query<Option<&RenderLayers>>,
    already_processed: Query<(), With<OriginalRenderLayers>>,
) {
    for subject in &subjects {
        for entity in std::iter::once(subject).chain(children.iter_descendants(subject)) {
            if already_processed.contains(entity) {
                continue;
            }
            let original = layers.get(entity).ok().flatten().cloned();
            let portrait_layers = original
                .clone()
                .unwrap_or_default()
                .with(PORTRAIT_RENDER_LAYER);
            commands.entity(entity).insert((
                portrait_layers,
                OriginalRenderLayers {
                    owner: subject,
                    layers: original,
                },
            ));
        }
    }
}

fn track_portrait_camera(
    targets: Query<&GlobalTransform>,
    children: Query<&Children>,
    named_nodes: Query<(&Name, &GlobalTransform)>,
    mut cameras: Query<(&DialoguePortraitCamera, &mut Transform)>,
) {
    for (camera, mut transform) in &mut cameras {
        let Ok(target) = targets.get(camera.0) else {
            continue;
        };

        let head = children.iter_descendants(camera.0).find_map(|entity| {
            let (name, transform) = named_nodes.get(entity).ok()?;
            (name.as_str() == "Head").then_some(transform)
        });
        let framing_target = head.unwrap_or(target);
        let focus = framing_target.translation() + Vec3::Y * 0.1;
        let position = focus + framing_target.forward().as_vec3() * 1.5;
        *transform = Transform::from_translation(position).looking_at(focus, Vec3::Y);
    }
}

fn speak_dialogue(
    mut commands: Commands,
    time: Res<Time>,
    keyboard: Res<ButtonInput<KeyCode>>,
    stop_chars: Res<StopChars>,
    sink_query: Query<&AudioSink>,
    mut dialogue_events: MessageWriter<DialogueEvent>,
    mut text_query: Query<
        (
            Entity,
            &mut Text,
            &mut TextMotor,
            &DialoguePitchRange,
            &mut DialogueNext,
        ),
        With<DialogueText>,
    >,
) {
    let Ok((e_text, mut text, mut motor, pitch_range, mut next)) = text_query.single_mut() else {
        return;
    };

    if keyboard.just_pressed(KeyCode::Enter) {
        if motor.finished {
            match &*next {
                DialogueNext::Continue(continuation) => {
                    text.0.clear();
                    motor.chars = continuation.chars().collect::<Vec<_>>().into_iter();
                    motor.acc = 0.0;
                    motor.time_since_blip = 0.0;
                    motor.finished = false;
                    motor.skip = false;
                    *next = DialogueNext::Finish;
                }
                DialogueNext::Finish => {
                    dialogue_events.write(DialogueEvent::Finish);
                    return;
                }
            }
        } else {
            motor.skip = true;
        }
    }

    if motor.finished {
        return;
    }

    motor.acc += time.delta_secs();
    motor.time_since_blip += time.delta_secs();
    let char_delay = 1.0 / motor.cps;
    let mut blip_count = 0;

    while motor.skip || motor.acc >= char_delay {
        match motor.chars.next() {
            Some(c) => {
                text.0.push(c);

                if !c.is_whitespace() && motor.time_since_blip >= motor.time_debounce {
                    blip_count += 1;
                    motor.time_since_blip = 0.0;
                }

                if (c.is_whitespace() || c == '"') && stop_chars.0.contains(&motor.latest_char) {
                    motor.acc -= motor.stop_delay;
                } else {
                    motor.acc -= char_delay;
                }

                motor.latest_char = c;
            }
            None => {
                motor.finished = true;
                motor.skip = false;
                break;
            }
        }
    }

    if motor.overlap {
        for _ in 0..blip_count {
            let speed = sample_pitch(&pitch_range.0);
            commands.spawn((
                AudioPlayer::new(motor.blip.clone()),
                PlaybackSettings {
                    speed,
                    ..PlaybackSettings::DESPAWN
                },
            ));
        }
    } else if blip_count > 0 {
        let speed = sample_pitch(&pitch_range.0);
        if let Ok(sink) = sink_query.get(e_text) {
            sink.stop();
        }
        commands.entity(e_text).insert((
            AudioPlayer::new(motor.blip.clone()),
            PlaybackSettings {
                speed,
                ..PlaybackSettings::REMOVE
            },
        ));
    }
}

fn sample_pitch(range: &Range<f32>) -> f32 {
    if range.start.is_finite() && range.end.is_finite() && range.start < range.end {
        rand::rng().random_range(range.clone())
    } else {
        1.0
    }
}
