use bevy::{animation::RepeatAnimation, math::VectorSpace, prelude::*};
use std::time::Duration;

use super::UnitFont;
use crate::{
    actions::action::{Cast, Melee},
    asset::{AnimatorEntity, AnimatorInitializer},
    field::{Field, HexCoord, OccupyingCell},
    turn::Team,
};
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

pub(super) fn return_to_idle(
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

/// Temporarily blends every standard material on a unit toward `color`.
/// `t` is the blend amount: 0 keeps the original color, 1 uses the tint.
#[derive(Component, Debug, Clone)]
pub struct UnitTint {
    pub color: Color,
    pub t: f32,
}

/// Original material handle retained while a unit tint is applied.
#[derive(Component)]
pub(super) struct OriginalUnitMaterial {
    original: Handle<StandardMaterial>,
    tinted: Handle<StandardMaterial>,
}

pub(super) fn apply_unit_tint(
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

pub(super) fn refresh_unit_tint_materials(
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

pub(super) fn remove_unit_tint(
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
