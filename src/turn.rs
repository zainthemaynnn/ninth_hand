use std::{f32::consts::TAU, time::Duration};

use bevy::{ecs::system::BoxedSystem, prelude::*};
use bevy_asset_loader::prelude::*;
use bevy_tweening::{Lens, PlaybackState, Tween, TweenAnim, lens::UiPositionLens};

use crate::{
    actions::{
        action::{AvailableAction, Played, QueuedAction, SelectedAction},
        draw::{DrawCount, DrawEvent, shuffle_selected_actions},
        target::{SecondaryTarget, Target},
    },
    asset::{GameState, UiRightLens},
    damage::Dead,
    director::Director,
    enemy::ai::PlannedTarget,
    systems::countdown_to_state,
    ui::{UiRumble, wheel},
};

#[derive(Clone, Eq, PartialEq, Debug, Hash, Default, SubStates)]
#[source(GameState = GameState::InGame)]
pub enum TurnState {
    EnemySelect,
    PlayerStart,
    Player,
    PlayerBusy,
    PlayerDone,
    CpuStart,
    Cpu,
    CpuBusy,
    CpuDone,
    #[default]
    Neutral,
    NeutralBusy,
}

pub struct TurnPlugin;

pub fn play_queued_actions(
    mut commands: Commands,
    queued_actions: Query<Entity, With<QueuedAction>>,
    directors: Query<Entity, With<Director>>,
) {
    for e_action in &queued_actions {
        commands.trigger(Played { entity: e_action });
        commands
            .entity(e_action)
            .remove::<(QueuedAction, SelectedAction, PlannedTarget)>();
    }

    for e_director in &directors {
        commands.entity(e_director).despawn();
    }

}

impl Plugin for TurnPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<TurnState>()
            .configure_loading_state(
                LoadingStateConfig::new(GameState::AssetLoading).load_collection::<TurnUiAssets>(),
            )
            .add_systems(
                OnEnter(GameState::InGame),
                (insert_player_turn_button, spawn_turn_wheel),
            )
            .add_systems(
                OnEnter(TurnState::PlayerStart),
                (
                    (
                        sync_wheel_rotation_to_turn_state(Rot2::radians(2.0 * TAU / 3.0)),
                        set_ally_rival::<Player, Cpu>,
                        show_player_turn_button,
                        (draw_actions::<Player>, shuffle_selected_actions).chain(),
                    ),
                    |mut next_state: ResMut<NextState<TurnState>>| {
                        next_state.set(TurnState::Player);
                    },
                )
                    .chain(),
            )
            .add_systems(
                Update,
                advance_player_turn_button.run_if(in_state(TurnState::Player)),
            )
            .add_systems(
                OnEnter(TurnState::Player),
                (
                    crate::systems::clear_all::<Target>,
                    crate::systems::clear_all::<SecondaryTarget>,
                ),
            )
            .add_systems(
                Update,
                check_for_player_turn_done.run_if(in_state(TurnState::PlayerBusy)),
            )
            .add_systems(
                OnEnter(TurnState::PlayerDone),
                (
                    hide_player_turn_button,
                    kill_units::<Cpu>,
                    remove_all_available_actions,
                ),
            )
            .add_systems(
                Update,
                countdown_to_state(TurnState::CpuStart, Duration::from_millis(1000))
                    .run_if(in_state(TurnState::PlayerDone)),
            )
            .add_systems(
                OnEnter(TurnState::CpuStart),
                (
                    sync_wheel_rotation_to_turn_state(Rot2::radians(0.0)),
                    set_ally_rival::<Cpu, Player>,
                    remove_all_available_actions,
                    (draw_actions::<Cpu>, shuffle_selected_actions).chain(),
                    play_queued_actions,
                    // advance_enemy_turn,
                    |mut next_state: ResMut<NextState<TurnState>>| {
                        next_state.set(TurnState::Cpu);
                    },
                ),
            )
            .add_systems(
                OnEnter(TurnState::EnemySelect),
                (
                    set_ally_rival::<Cpu, Player>,
                    |mut next_state: ResMut<NextState<TurnState>>| {
                        next_state.set(TurnState::PlayerStart);
                    },
                ),
            )
            // placeholders for now
            .add_systems(
                Update,
                countdown_to_state(TurnState::Neutral, Duration::from_millis(1000))
                    .run_if(in_state(TurnState::Cpu)),
            )
            .add_systems(
                OnEnter(TurnState::Neutral),
                (
                    sync_wheel_rotation_to_turn_state(Rot2::radians(TAU / 3.0)),
                    // advance_neutral_turn,
                ),
            )
            .add_systems(
                Update,
                countdown_to_state(TurnState::EnemySelect, Duration::from_millis(1000))
                    .run_if(in_state(TurnState::Neutral)),
            );
    }
}

#[derive(AssetCollection, Resource)]
pub struct TurnUiAssets {
    #[asset(path = "img/smile.png")]
    pub smile: Handle<Image>,
    #[asset(path = "img/mortal.png")]
    pub mortal: Handle<Image>,
    #[asset(path = "img/terrain.png")]
    pub terrain: Handle<Image>,
}

/// Describes components related to the current turn's player.
#[derive(Component, Default)]
pub struct Ally;

/// Describes components related to the current turn's enemy.
#[derive(Component, Default)]
pub struct Rival;

pub trait Team: Component {}

#[derive(Component, Default)]
pub struct Player;

impl Team for Player {}

#[derive(Component, Default)]
pub struct Cpu;

impl Team for Cpu {}

pub fn set_ally_rival<A: Component, R: Component>(
    mut commands: Commands,
    ally_query: Query<Entity, With<A>>,
    rival_query: Query<Entity, With<R>>,
) {
    for e_ally in ally_query {
        commands.entity(e_ally).remove::<Rival>().insert(Ally);
    }

    for e_rival in rival_query {
        commands.entity(e_rival).remove::<Ally>().insert(Rival);
    }
}

#[derive(Component, Default)]
pub struct EndTurnButton;

pub fn insert_player_turn_button(mut commands: Commands) {
    let mut tween_anim = TweenAnim::new(Tween::new(
        EaseFunction::QuadraticIn,
        Duration::from_millis(200),
        UiPositionLens {
            start: UiRect::right(Val::Px(0.0)),
            end: UiRect::right(Val::Px(-48.0)),
        },
    ))
    .with_destroy_on_completed(false);
    tween_anim.playback_state = PlaybackState::Paused;

    commands
        .spawn((
            EndTurnButton,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(50.0),
                right: Val::Percent(0.0),
                width: Val::Px(48.0),
                height: Val::Px(240.0),
                padding: UiRect::all(Val::Px(10.0)),
                border_radius: BorderRadius::left(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                align_content: AlignContent::Center,
                justify_content: JustifyContent::Center,
                ..Default::default()
            },
            BackgroundColor(Color::BLACK),
            UiTransform::from_xy(Val::Auto, Val::Px(-120.0)),
            Interaction::default(),
            tween_anim,
        ))
        .with_children(|parent| {
            for (i, letter) in "KILL".chars().enumerate() {
                parent.spawn((
                    Text(letter.into()),
                    TextFont {
                        font_size: FontSize::Px(48.0),
                        ..default()
                    },
                    TextLayout {
                        justify: Justify::Center,
                        linebreak: LineBreak::AnyCharacter,
                    },
                    UiRumble {
                        center: Val2::ZERO,
                        strength: Val2::ZERO,
                        speed: 8.0,
                        t: i as f32 * 100.0,
                    },
                ));
            }
        });
}

pub fn show_player_turn_button(mut button_query: Query<&mut TweenAnim, With<EndTurnButton>>) {
    let mut anim = button_query.single_mut().unwrap();

    let show_tween = Tween::new(
        EaseFunction::QuadraticIn,
        Duration::from_millis(200),
        UiRightLens {
            start: Val::Px(-48.0),
            end: Val::Px(0.0),
        },
    );

    anim.set_tweenable(show_tween).unwrap();
    anim.playback_state = PlaybackState::Playing;
}

pub fn hide_player_turn_button(mut button_query: Query<&mut TweenAnim, With<EndTurnButton>>) {
    let mut anim = button_query.single_mut().unwrap();

    let hide_tween = Tween::new(
        EaseFunction::QuadraticIn,
        Duration::from_millis(200),
        UiRightLens {
            start: Val::Px(0.0),
            end: Val::Px(-48.0),
        },
    );

    anim.set_tweenable(hide_tween).unwrap();
    anim.playback_state = PlaybackState::Playing;
}

pub fn advance_player_turn_button(
    interaction_query: Query<(Entity, &Interaction), (Changed<Interaction>, With<EndTurnButton>)>,
    children_query: Query<&Children>,
    mut rumble_query: Query<&mut UiRumble>,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    for (e_button, interaction) in interaction_query {
        let children = children_query.get(e_button).unwrap();
        match *interaction {
            Interaction::Pressed => {
                next_state.set(TurnState::PlayerDone);
            }
            Interaction::Hovered => {
                for e_child in children {
                    let mut rumble = rumble_query.get_mut(*e_child).unwrap();
                    rumble.strength = Val2::all(Val::Px(2.0));
                }
            }
            Interaction::None => {
                for e_child in children {
                    let mut rumble = rumble_query.get_mut(*e_child).unwrap();
                    rumble.strength = Val2::all(Val::ZERO);
                }
            }
        }
    }
}

pub fn advance_enemy_turn(mut next_state: ResMut<NextState<TurnState>>) {
    next_state.set(TurnState::Neutral);
}

pub fn advance_neutral_turn(mut next_state: ResMut<NextState<TurnState>>) {
    next_state.set(TurnState::PlayerStart);
}

// dummy turn wait thing
pub fn plr_busy_wait(
    time: Res<Time>,
    // Local timer initialized automatically to a 1.0 second non-repeating fuse
    mut my_timer: Local<Timer>,
    mut initialized: Local<bool>,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    // Setup the timer properties on the very first frame it runs
    if !*initialized {
        *my_timer = Timer::new(Duration::from_secs(1), TimerMode::Once);
        *initialized = true;
    }

    // 1. Manually tick the timer forward by the elapsed frame time
    my_timer.tick(time.delta());

    // 2. Check if the 1 second wait just completed on this exact frame
    if my_timer.just_finished() {
        *initialized = false;
        next_state.set(TurnState::Cpu);
    }
}

pub fn remove_all_available_actions(
    mut commands: Commands,
    action_query: Query<Entity, With<AvailableAction>>,
) {
    for e_action in action_query {
        commands.entity(e_action).remove::<AvailableAction>();
    }
}

pub fn draw_actions<T: Team>(
    mut draw_events: MessageWriter<DrawEvent>,
    collection_query: Query<(Entity, &DrawCount), With<T>>,
) {
    info!("drawing...");
    for (e_unit, draw_count) in collection_query {
        info!("{:?}", draw_count);
        draw_events.write(DrawEvent {
            amount: draw_count.amount,
            unit: e_unit,
        });
    }
}

pub fn kill_units<T: Team>(
    dead_query: Query<Entity, (With<Dead>, With<T>)>,
    mut commands: Commands,
) {
    for e_dead in dead_query {
        commands.trigger(Killed { entity: e_dead });
    }
}

#[derive(EntityEvent)]
pub struct Killed {
    pub entity: Entity,
}

/// While this component exists, the turn will be blocked from finishing.
#[derive(Component, Debug, Default)]
pub struct TurnHanger;

pub fn check_for_player_turn_done(
    target_query: Query<(), With<TurnHanger>>,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    if target_query.is_empty() {
        info!("return to player state");
        next_state.set(TurnState::Player);
    }
}

pub fn check_for_cpu_turn_done(
    target_query: Query<(), With<TurnHanger>>,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    if target_query.is_empty() {
        info!("return to player state");
        next_state.set(TurnState::Cpu);
    }
}

#[derive(Component, Clone, Default)]
pub struct TurnWheel;

struct ClockwiseUiRotationLens {
    start: f32,
    end: f32,
}

impl Lens<UiTransform> for ClockwiseUiRotationLens {
    fn lerp(&mut self, mut target: Mut<'_, UiTransform>, ratio: f32) {
        target.rotation = Rot2::radians(self.start + (self.end - self.start) * ratio);
    }
}

pub fn spawn_turn_wheel(mut commands: Commands, assets: Res<TurnUiAssets>) {
    let radius = 120.0;
    let diameter = radius * 2.0;

    commands.spawn_scene(bsn! {
        Node {
            position_type: PositionType::Absolute,
            top: percent(0.0),
            left: percent(50.0),
            width: px(diameter),
            height: px(diameter),
        }
        UiTransform::from_translation(Val2::new(px(-radius), px(-radius)))

        Children [
            Node {
                width: px(diameter),
                height: px(diameter),
            }
            TurnWheel

            Children [
                wheel::wheel(
                    radius,
                    80.0,
                    vec![assets.terrain.clone(), assets.mortal.clone(), assets.smile.clone()],
                ),
            ]
        ]
    });
}

pub fn sync_wheel_rotation_to_turn_state(rotation: Rot2) -> BoxedSystem {
    Box::new(IntoSystem::into_system(
        move |mut commands: Commands, wheel: Single<(Entity, &UiTransform), With<TurnWheel>>| {
            let (e_wheel, transform) = wheel.into_inner();
            let start = transform.rotation.as_radians().rem_euclid(TAU);
            let mut end = rotation.as_radians().rem_euclid(TAU);
            if end < start {
                end += TAU;
            }
            let tween = Tween::new(
                EaseFunction::QuadraticIn,
                Duration::from_millis(600),
                ClockwiseUiRotationLens { start, end },
            );
            commands.entity(e_wheel).insert(TweenAnim::new(tween));
        },
    ))
}
