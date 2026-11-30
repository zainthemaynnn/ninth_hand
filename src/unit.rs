use bevy::{animation::RepeatAnimation, color::palettes, math::VectorSpace, prelude::*};
use std::time::Duration;

use crate::{
    actions::{
        action::{Action, Cast, Melee, OwnedByUnit, QueuedAction},
        card::{self, CardArt, CardAssets, CardTextColor},
        draw::DrawCount,
    },
    asset::{AnimatorEntity, AnimatorInitializer, GameState},
    damage::{DamageAssets, DamageBuffer, DamageVariant, Health, HealthCap, Resist},
    field::{Field, HexCoord, HoveredCell, MovementStack, OccupiedByUnit, OccupyingCell},
    systems::enforce_one,
    turn::{Cpu, Player, Team},
};

pub struct UnitPlugin;

impl Plugin for UnitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::InGame), spawn_unit_details_window)
            .add_systems(
                Update,
                (
                    reposition::<Player>,
                    reposition::<Cpu>,
                    refresh_hovered_unit_health,
                    refresh_unit_tint_materials,
                    return_to_idle,
                ),
            )
            .add_observer(show_unit_details)
            .add_observer(show_queued_action_card)
            .add_observer(hide_unit_details)
            .add_observer(hide_queued_action_card)
            .add_observer(show_unit_health)
            .add_observer(show_unit_resist)
            .add_observer(show_unit_text)
            .add_observer(apply_unit_tint)
            .add_observer(remove_unit_tint)
            .add_observer(select_unit)
            .add_observer(deselect_unit_on_cell_unhover)
            .add_observer(enforce_one::<HoveredUnit>);
    }
}

#[derive(Component, Default)]
#[require(
    Health,
    Resist,
    DamageBuffer,
    Transform,
    DrawCount { amount: 3 },
    MovementStack,
    OccupyingCell(Entity::PLACEHOLDER)
)]
pub struct Unit;

#[derive(Component)]
pub struct UnitDesc {
    pub name: &'static str,
    pub passive: &'static str,
    pub flavor: &'static str,
}

/// Unique numerical identifier for the unit. Various ordering systems use it.
#[derive(Component, Debug, Clone, FromTemplate)]
pub struct UnitPriority(pub u32);

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct HoveredUnit;

#[derive(Resource)]
pub struct ActiveUnits(pub Vec<Entity>);

pub fn reposition<T: Team + Component>(
    field: Res<Field<T>>,
    q_moved_units: Query<(&mut Transform, &OccupyingCell), (Changed<OccupyingCell>, With<T>)>,
    q_hexcoord: Query<&HexCoord>,
) {
    for (mut tf, OccupyingCell(e_cell)) in q_moved_units {
        let cell_hexcoord = q_hexcoord.get(*e_cell).unwrap();
        *tf = field.to_world_space(*cell_hexcoord);
        info!("unit moved to {:?}", cell_hexcoord);
    }
}

#[derive(Component, Debug, Clone, Default)]
pub struct UnitDetailsWindow;

#[derive(Component, Clone, FromTemplate)]
pub struct QueuedActionWindow;

#[derive(Component, Debug, Clone, FromTemplate)]
pub struct HealthBar;

#[derive(Component, Debug, Clone, Default)]
pub struct UnitResistDetailsVariant(pub DamageVariant);

#[derive(Component, Debug, Clone, FromTemplate)]
pub struct UnitName;

#[derive(Component, Debug, Clone, FromTemplate)]
pub struct UnitDescription;

#[derive(Component, Debug, Clone, FromTemplate)]
pub struct UnitFlavor;

pub fn spawn_unit_details_window(mut commands: Commands, damage_assets: Res<DamageAssets>) {
    #[rustfmt::skip]
    let resist_value_l = &DamageVariant::VALUES[0..2];
    let resist_value_m = &DamageVariant::VALUES[2..5];
    let resist_value_r = &DamageVariant::VALUES[5..7];
    let resist_values: Vec<Box<&[DamageVariant]>> = vec![
        Box::new(resist_value_r),
        Box::new(resist_value_m),
        Box::new(resist_value_l),
    ];

    commands.spawn_scene(bsn! {
        #MainWindow
        UnitDetailsWindow
        Visibility::Hidden
        Node {
            position_type: PositionType::Absolute,
            top: Val::ZERO,
            right: Val::ZERO,
            margin: UiRect::all(Val::Px(8.0)),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            height: Val::Px(160.0),
            column_gap: Val::Px(8.0),
        }
        BackgroundColor(Color::NONE)

        Children [
            // (
            //     #Photo
            //     Node {
            //         height: Val::Auto,
            //         aspect_ratio: { Some(1.0) },
            //         align_self: AlignSelf::Stretch,
            //     }
            //     ImageNode::default()
            // ),

            (
                #QueuedActionWindow
                QueuedActionWindow
                Node {
                    display: Display::None,
                    width: Val::Px(180.0),
                    height: Val::Px(240.0),
                    flex_shrink: 0.0,
                }
            ),

            (
                Node {
                    position_type: PositionType::Relative,
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    height: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    column_gap: Val::Px(8.0),
                }
                BackgroundColor({ palettes::basic::BLACK.with_alpha(0.5) })
                Children [
                    {
                        bsn! {
                            #ResistValues
                            Node {
                                display: Display::Flex,
                                flex_direction: FlexDirection::RowReverse,
                                align_items: AlignItems::Center,
                            }
                            Children [
                                {
                                    resist_values.iter().map(|resist_values_col| {
                                        bsn! {
                                            Node {
                                                display: Display::Flex,
                                                flex_direction: FlexDirection::Column,
                                            }
                                            Children [
                                                {
                                                    resist_values_col.iter().map(|damage_ty| {
                                                        bsn! {
                                                            Node {
                                                                display: Display::Flex,
                                                                flex_direction: FlexDirection::Row,
                                                                padding: UiRect::all(Val::Px(4.0)),
                                                            }
                                                            Children [
                                                                (
                                                                    Node {
                                                                        height: Val::Px(28.0),
                                                                        aspect_ratio: { Some(1.0) },
                                                                    }
                                                                    ImageNode {
                                                                        image: { damage_assets.icon_from_damage_variant(*damage_ty).unwrap().clone() },
                                                                        color: { damage_ty.color() },
                                                                    }
                                                                ),
                                                                (
                                                                    UnitResistDetailsVariant({*damage_ty})
                                                                    Text::new("1.0x")
                                                                    TextColor
                                                                )
                                                            ]
                                                        }
                                                    }).collect::<Vec<_>>()
                                                }
                                            ]
                                        }
                                    }).collect::<Vec<_>>()
                                }
                            ]
                        }
                    }

                    (
                        #Text
                        Node {
                            display: Display::Flex,
                            flex_direction: FlexDirection::Column,
                            width: Val::Px(400.0),
                        }
                        Children [
                            (
                                #Name
                                UnitName
                                Text::new("Mortal")
                                TextFont { font_size: { FontSize::Px(24.0) } }
                            ),
                            (
                                #UnitDescription
                                UnitDescription
                                Text::new("A useless mortal.")
                            ),
                            (
                                #UnitFlavor
                                UnitFlavor
                                Text::new("\"I'm just a guy.\"")
                                TextColor({ palettes::css::GRAY })
                                TextFont { font_size: { FontSize::Px(16.0) } }
                            )
                        ]
                    ),

                    (
                        #HealthBar
                        HealthBar
                        Node {
                            position_type: PositionType::Absolute,
                            top: Val::Percent(100.0),
                            width: Val::Percent(100.0),
                            left: Val::ZERO,
                            height: Val::Px(10.0),
                        }
                        BackgroundColor(Color::from(palettes::basic::RED))
                    ),
                ]
            ),
        ]
    });
}

pub fn show_queued_action_card(
    trigger: On<Add, HoveredUnit>,
    mut commands: Commands,
    card_assets: Res<CardAssets>,
    mut card_window_query: Query<(Entity, &mut Node), With<QueuedActionWindow>>,
    action_query: Query<
        (&Action, Option<&CardTextColor>, &CardArt, &OwnedByUnit),
        With<QueuedAction>,
    >,
    unit_font_query: Query<Option<&UnitFont>>,
) {
    let (e_card_window, mut card_window_node) = card_window_query.single_mut().unwrap();
    commands.entity(e_card_window).despawn_related::<Children>();

    let Some((action, card_text_color, card_art, _)) = action_query
        .iter()
        .find(|(_, _, _, owned_by)| owned_by.0 == trigger.entity)
    else {
        card_window_node.display = Display::None;
        return;
    };

    let font = unit_font_query
        .get(trigger.entity)
        .unwrap()
        .map(|unit_font| unit_font.0.clone())
        .unwrap_or_default();
    let image = card_assets
        .card_art
        .get(card_art.0)
        .expect(format!("missing card art {0}", card_art.0).as_str())
        .clone();

    card_window_node.display = Display::Flex;
    commands
        .spawn_scene(card::create_action_card(
            action,
            font,
            card_text_color
                .map(|color| color.0.clone())
                .unwrap_or(TextColor(Color::BLACK)),
        ))
        .insert((ChildOf(e_card_window), ImageNode::new(image)));
}

pub fn hide_queued_action_card(
    _trigger: On<Remove, HoveredUnit>,
    mut commands: Commands,
    mut card_window_query: Query<(Entity, &mut Node), With<QueuedActionWindow>>,
) {
    let (e_card_window, mut card_window_node) = card_window_query.single_mut().unwrap();
    card_window_node.display = Display::None;
    commands.entity(e_card_window).despawn_related::<Children>();
}

pub fn show_unit_details(
    _trigger: On<Add, HoveredUnit>,
    mut ui_query: Query<&mut Visibility, With<UnitDetailsWindow>>,
) {
    let mut visibility = ui_query.single_mut().unwrap();
    *visibility = Visibility::Visible;
}

pub fn hide_unit_details(
    _trigger: On<Remove, HoveredUnit>,
    mut ui_query: Query<&mut Visibility, With<UnitDetailsWindow>>,
) {
    let mut visibility = ui_query.single_mut().unwrap();
    *visibility = Visibility::Hidden;
}

pub fn show_unit_health(
    trigger: On<Add, HoveredUnit>,
    unit_query: Query<(&Health, &HealthCap)>,
    mut health_bar_query: Query<&mut Node, With<HealthBar>>,
) {
    let (health, health_cap) = unit_query.get(trigger.entity).unwrap();

    let mut health_bar_node = health_bar_query.single_mut().unwrap();
    health_bar_node.width = Val::Percent(health.0 / health_cap.0 * 100.0);
}

pub fn refresh_hovered_unit_health(
    hovered_unit_query: Query<(&Health, &HealthCap), (With<HoveredUnit>, Changed<Health>)>,
    mut health_bar_query: Query<&mut Node, With<HealthBar>>,
) {
    for (health, health_cap) in &hovered_unit_query {
        let Ok(mut health_bar_node) = health_bar_query.single_mut() else {
            return;
        };

        health_bar_node.width = Val::Percent(health.0 / health_cap.0 * 100.0);
    }
}

pub fn show_unit_resist(
    trigger: On<Add, HoveredUnit>,
    _commands: Commands,
    unit_query: Query<&Resist>,
    resist_query: Query<(&mut Text, &mut TextColor, &UnitResistDetailsVariant)>,
) {
    let resist = unit_query.get(trigger.entity).unwrap();

    for (mut text, mut color, damage_ty) in resist_query {
        let resist_value = resist.0.get(&damage_ty.0).unwrap_or(&1.0f32);
        text.0 = format!("{0:.1}x", resist_value);
        if *resist_value < 1.0 {
            color.0 = palettes::css::GRAY
                .lerp(palettes::css::WHITE, *resist_value)
                .into();
        } else {
            color.0 = palettes::css::WHITE
                .lerp(palettes::css::RED, f32::min(resist_value - 1.0, 1.0))
                .into();
        }
    }
}

pub fn show_unit_text(
    trigger: On<Add, HoveredUnit>,
    unit_query: Query<&UnitDesc>,
    mut text_query: ParamSet<(
        Query<&mut Text, With<UnitName>>,
        Query<&mut Text, With<UnitDescription>>,
        Query<&mut Text, With<UnitFlavor>>,
    )>,
) {
    let desc = unit_query.get(trigger.entity).unwrap();
    text_query.p0().single_mut().unwrap().0 = desc.name.to_owned();
    text_query.p1().single_mut().unwrap().0 = desc.passive.to_owned();
    text_query.p2().single_mut().unwrap().0 = format!("\"{0}\"", desc.flavor.to_owned());
}

pub fn select_unit(
    trigger: On<Add, HoveredCell>,
    mut commands: Commands,
    cell_query: Query<Option<&OccupiedByUnit>>,
    selected_query: Query<Entity, With<HoveredUnit>>,
) {
    if let Some(e_unit) = cell_query.get(trigger.entity).unwrap() {
        // lol?? how do you actually get the entity in here?
        commands
            .entity(e_unit.iter().next().unwrap())
            .insert(HoveredUnit);
    } else {
        if let Ok(e_unit) = selected_query.single() {
            commands.entity(e_unit).remove::<HoveredUnit>();
        }
    }
}

pub fn deselect_unit_on_cell_unhover(
    trigger: On<Remove, HoveredCell>,
    mut commands: Commands,
    cell_query: Query<Option<&OccupiedByUnit>>,
) {
    let Ok(Some(occupied_by)) = cell_query.get(trigger.entity) else {
        return;
    };

    commands.entity(occupied_by.get()).remove::<HoveredUnit>();
}

pub fn spawn_at_location<T: UnitType + Default, F: Team>(
    coord: HexCoord,
) -> impl bevy::ecs::system::System<In = (), Out = Result<Entity>> {
    IntoSystem::into_system(
        move |mut commands: Commands,
              field: Res<Field<F>>,
              assets: Res<T::ModelResource>,
              mut graphs: ResMut<Assets<AnimationGraph>>| {
            let Some(e_cell) = field.cells.get(&coord) else {
                return Err(BevyError::new(
                    Severity::Error,
                    format!("coord {:?} not found in field cells", coord),
                ));
            };

            info!("spawn success at {:?}", coord);

            let mut graph = AnimationGraph::new();
            let animations = T::Animations::new(&assets, &mut graph);

            let mut entity = commands.spawn((
                T::default(),
                WorldAssetRoot(assets.model_handle()),
                OccupyingCell(*e_cell),
                AnimatorInitializer {
                    graph: graphs.add(graph),
                    idle: animations.idle(),
                },
                animations,
            ));

            entity
                .observe(play_melee_animation::<T::Animations>)
                .observe(play_cast_animation::<T::Animations>);

            if let Some(h_font) = assets.font_handle() {
                entity.insert(UnitFont(h_font));
            }

            Ok(entity.id())
        },
    )
}

pub trait UnitAssetResource: Resource {
    fn model_handle(&self) -> Handle<WorldAsset>;
    fn font_handle(&self) -> Option<Handle<Font>> {
        None
    }
}

pub trait UnitAnimations: Component {
    type Assets: UnitAssetResource;
    fn new(assets: &Self::Assets, graph: &mut AnimationGraph) -> Self;
    fn idle(&self) -> Option<Vec<AnimationNodeIndex>> {
        None
    }
    fn melee(&self) -> Option<AnimationNodeIndex> {
        None
    }
    fn cast(&self) -> Option<AnimationNodeIndex> {
        None
    }
}

pub trait UnitType: Component {
    type ModelResource: UnitAssetResource;
    type Animations: UnitAnimations<Assets = Self::ModelResource>;
}

fn play_melee_animation<T: UnitAnimations>(
    trigger: On<Melee>,
    animations: Query<&T>,
    unit_query: Query<&AnimatorEntity>,
    mut animator_query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let Ok(animations) = animations.get(trigger.entity) else {
        return;
    };
    let Some(animation) = animations.melee() else {
        return;
    };
    let Ok(AnimatorEntity(e_animator)) = unit_query.get(trigger.entity) else {
        return;
    };
    let Ok((mut animator, mut transitions)) = animator_query.get_mut(*e_animator) else {
        return;
    };

    transitions.play(animator.as_mut(), animation, Duration::from_millis(200));
}

fn play_cast_animation<T: UnitAnimations>(
    trigger: On<Cast>,
    animations: Query<&T>,
    unit_query: Query<&AnimatorEntity>,
    mut animator_query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let Ok(animations) = animations.get(trigger.entity) else {
        return;
    };
    let Some(animation) = animations.cast() else {
        return;
    };
    let Ok(AnimatorEntity(e_animator)) = unit_query.get(trigger.entity) else {
        return;
    };
    let Ok((mut animator, mut transitions)) = animator_query.get_mut(*e_animator) else {
        return;
    };

    transitions.play(animator.as_mut(), animation, Duration::from_millis(200));
}

fn return_to_idle(
    units: Query<(&AnimatorInitializer, &AnimatorEntity)>,
    mut animators: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    for (initializer, AnimatorEntity(e_animator)) in &units {
        let Some(idle_animations) = initializer.idle.as_ref() else {
            continue;
        };
        let Some(&idle_animation) = idle_animations.last() else {
            continue;
        };
        let Ok((mut animator, mut transitions)) = animators.get_mut(*e_animator) else {
            continue;
        };
        let Some(main_animation) = transitions.get_main_animation() else {
            continue;
        };

        if idle_animations.contains(&main_animation) {
            continue;
        }
        let Some(active_animation) = animator.animation(main_animation) else {
            continue;
        };
        if !active_animation.is_finished() {
            continue;
        }

        transitions
            .play(&mut animator, idle_animation, Duration::from_millis(200))
            .set_repeat(RepeatAnimation::Forever);
    }
}

#[derive(Component, Debug, Clone)]
pub struct UnitColor(pub Color);

#[derive(Component, Debug, Clone)]
pub struct UnitFont(pub Handle<Font>);

/// Temporarily blends every standard material on a unit toward `color`.
/// `t` is the blend amount: 0 keeps the original color, 1 uses the tint.
#[derive(Component, Debug, Clone)]
pub struct UnitTint {
    pub color: Color,
    pub t: f32,
}

/// Original material handle retained while a unit tint is applied.
#[derive(Component)]
struct OriginalUnitMaterial {
    original: Handle<StandardMaterial>,
    tinted: Handle<StandardMaterial>,
}

fn apply_unit_tint(
    trigger: On<Add, UnitTint>,
    mut commands: Commands,
    children: Query<&Children>,
    tint_query: Query<&UnitTint>,
    material_query: Query<(
        &MeshMaterial3d<StandardMaterial>,
        Option<&OriginalUnitMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(tint) = tint_query.get(trigger.entity) else {
        return;
    };

    for entity in children.iter_descendants(trigger.entity) {
        let Ok((material_handle, original_handle)) = material_query.get(entity) else {
            continue;
        };
        let original_handle = original_handle
            .map(|original| original.original.clone())
            .unwrap_or_else(|| material_handle.0.clone());
        let Some(original) = materials.get(&original_handle) else {
            continue;
        };
        let mut tinted = original.clone();
        tinted.base_color = original
            .base_color
            .to_linear()
            .lerp(tint.color.to_linear(), tint.t.clamp(0.0, 1.0))
            .into();
        let tinted_handle = materials.add(tinted);

        commands.entity(entity).insert((
            OriginalUnitMaterial {
                original: original_handle,
                tinted: tinted_handle.clone(),
            },
            MeshMaterial3d(tinted_handle),
        ));
    }
}

fn refresh_unit_tint_materials(
    units: Query<(Entity, &UnitTint)>,
    children: Query<&Children>,
    originals: Query<&OriginalUnitMaterial>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (unit, tint) in &units {
        for entity in children.iter_descendants(unit) {
            let Ok(original) = originals.get(entity) else {
                continue;
            };
            let Some(original_material) = materials.get(&original.original) else {
                continue;
            };
            let base_color = original_material.base_color;
            if let Some(mut tinted_material) = materials.get_mut(&original.tinted) {
                tinted_material.base_color = base_color
                    .to_linear()
                    .lerp(tint.color.to_linear(), tint.t.clamp(0.0, 1.0))
                    .into();
            }
        }
    }
}

fn remove_unit_tint(
    trigger: On<Remove, UnitTint>,
    mut commands: Commands,
    children: Query<&Children>,
    originals: Query<&OriginalUnitMaterial>,
) {
    for entity in children.iter_descendants(trigger.entity) {
        if let Ok(original) = originals.get(entity) {
            commands
                .entity(entity)
                .insert(MeshMaterial3d(original.original.clone()))
                .remove::<OriginalUnitMaterial>();
        }
    }
}
