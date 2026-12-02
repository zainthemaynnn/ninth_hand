use std::time::Duration;

use bevy::{platform::collections::HashMap, prelude::*};
use bevy_asset_loader::prelude::*;
use bevy_tweening::{AnimTarget, Lens, Tween, TweenAnim};

use crate::{
    asset::GameState,
    damage::{DamageVariant, Health, HealthCap, KillingSomething, Resist},
    systems::despawn_tween_entity,
    turn::{Killed, Player},
    unit::{
        Unit, UnitColor, UnitDesc, UnitPriority,
        animation::{UnitTint, UnitType},
    },
};

pub mod action;
pub mod glyph;
pub mod model;

pub struct SymmetraPlugin;

impl Plugin for SymmetraPlugin {
    fn build(&self, app: &mut App) {
        app.configure_loading_state(
            LoadingStateConfig::new(GameState::AssetLoading)
                .load_collection::<model::SymmetraAssets>(),
        )
        .init_resource::<glyph::HexGlow>()
        .init_resource::<glyph::GlyphVisuals>()
        .add_observer(symmetra_kill_effect)
        .add_observer(glyph::glyph_on_cell_enter)
        .add_observer(glyph::render_glyphs)
        .add_observer(glyph::derender_glyphs)
        .add_observer(glyph::spend_glyphcost)
        .add_systems(OnEnter(GameState::InGame), model::update_symmetra_color)
        .add_systems(Update, glyph::update_glyph_can_target);
    }
}
#[derive(Component, Default)]
#[require(
    Unit,
    UnitPriority(1),
    Player,
    UnitDesc {
        name: "Symmetra",
        passive: "Every turn, guaranteed to draw a random extra glyph.",
        flavor: "Go away.",
    },
    UnitColor(Srgba::hex("#C23EA4").unwrap().into()), // #780EC2 accent??
    Health(10.0),
    HealthCap(10.0),
    Resist(HashMap::from([
        (DamageVariant::Bash, 1.2),
        (DamageVariant::Slash, 1.2),
        (DamageVariant::Heat, 0.8),
        (DamageVariant::Cold, 0.8),
        (DamageVariant::Plague, 0.8),
    ])),
)]
pub struct Symmetra;

impl UnitType for Symmetra {
    type ModelResource = model::SymmetraAssets;
    type Animations = model::SymmetraAnimations;
}

struct TransformScaleLens {
    start: Vec3,
    end: Vec3,
}

impl Lens<Transform> for TransformScaleLens {
    fn lerp(&mut self, mut target: Mut<Transform>, ratio: f32) {
        target.scale = self.start.lerp(self.end, ratio);
    }
}

struct UnitTintLens {
    color: Color,
}

impl Lens<UnitTint> for UnitTintLens {
    fn lerp(&mut self, mut target: Mut<UnitTint>, ratio: f32) {
        target.color = self.color;
        target.t = ratio;
    }
}

fn symmetra_kill_effect(
    trigger: On<KillingSomething>,
    mut commands: Commands,
    symmetra_query: Query<&UnitColor, With<Symmetra>>,
) {
    let Ok(UnitColor(color)) = symmetra_query.get(trigger.entity) else {
        return;
    };
    let color = *color;
    let killed = trigger.killed;
    commands.entity(killed).observe(
        move |trigger: On<Killed>, mut commands: Commands, transforms: Query<&Transform>| {
            let entity = trigger.entity;
            let Ok(transform) = transforms.get(entity) else {
                return;
            };
            let start = transform.scale;
            let near_zero = 0.1;
            let z_compressed = Vec3::new(start.x, start.y, near_zero);
            let x_compressed = Vec3::new(near_zero, start.y, near_zero);
            let y_compressed = Vec3::splat(near_zero);
            let scale_tween = Tween::new(
                EaseFunction::QuadraticIn,
                Duration::from_millis(150),
                TransformScaleLens {
                    start,
                    end: z_compressed,
                },
            )
            .then(bevy_tweening::Delay::new(Duration::from_millis(500)))
            .then(Tween::new(
                EaseFunction::QuadraticIn,
                Duration::from_millis(150),
                TransformScaleLens {
                    start: z_compressed,
                    end: x_compressed,
                },
            ))
            .then(bevy_tweening::Delay::new(Duration::from_millis(500)))
            .then(Tween::new(
                EaseFunction::QuadraticIn,
                Duration::from_millis(150),
                TransformScaleLens {
                    start: x_compressed,
                    end: y_compressed,
                },
            ));

            commands.entity(entity).insert(UnitTint { color, t: 0.0 });
            commands
                .spawn((
                    TweenAnim::new(scale_tween),
                    AnimTarget::component::<Transform>(entity),
                ))
                .observe(despawn_tween_entity);
            commands
                .spawn((
                    TweenAnim::new(Tween::new(
                        EaseFunction::Linear,
                        Duration::from_millis(1450),
                        UnitTintLens { color },
                    )),
                    AnimTarget::component::<UnitTint>(entity),
                ))
                .observe(despawn_tween_entity);
        },
    );
}
