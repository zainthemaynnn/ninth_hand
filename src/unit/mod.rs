use bevy::prelude::*;

use crate::{
    actions::draw::DrawCount,
    asset::GameState,
    damage::{DamageBuffer, Health, Resist},
    field::{Field, HexCoord, MovementStack, OccupyingCell},
    turn::{Cpu, Player, Team},
};

pub mod animation;
pub mod movement;
pub mod ui;

use movement::{AvailableMoves, MoveCount};

pub struct UnitPlugin;

impl Plugin for UnitPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(movement::MovementPlugin)
            .add_systems(OnEnter(GameState::InGame), ui::spawn_unit_details_window)
            .add_systems(
                Update,
                (
                    reposition::<Player>,
                    reposition::<Cpu>,
                    ui::refresh_hovered_unit_health,
                    animation::refresh_unit_tint_materials,
                    animation::return_to_idle,
                ),
            )
            .add_observer(ui::show_unit_details)
            .add_observer(ui::show_queued_action_card)
            .add_observer(ui::hide_unit_details)
            .add_observer(ui::hide_queued_action_card)
            .add_observer(ui::show_unit_health)
            .add_observer(ui::show_unit_resist)
            .add_observer(ui::show_unit_text)
            .add_observer(animation::apply_unit_tint)
            .add_observer(animation::remove_unit_tint)
            .add_observer(ui::select_unit)
            .add_observer(ui::deselect_unit_on_cell_unhover)
            .add_observer(crate::systems::enforce_one::<HoveredUnit>);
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
    MoveCount { amount: 2 },
    AvailableMoves,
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

#[derive(Component, Debug, Clone)]
pub struct UnitColor(pub Color);

#[derive(Component, Debug, Clone)]
pub struct UnitFont(pub Handle<Font>);
