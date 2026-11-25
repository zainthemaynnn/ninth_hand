use bevy::prelude::*;
use rand::seq::{IteratorRandom, SliceRandom};

use crate::{
    actions::{
        action::{Action, AvailableAction, OwnedByUnit, OwnsAction, QueuedAction},
        draw::shuffle_selected_actions,
        target::CanTarget,
    },
    director::Director,
    field::{
        CellDirectorEnd, CellDirectorStart, Highlighter, OccupiedByUnit, OccupyingCell,
        curve_between_cells,
    },
    turn::{Cpu, TurnState, draw_actions},
};

pub struct AIPlugin;

impl Plugin for AIPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(TurnState::EnemySelect),
            (
                draw_actions::<Cpu>,
                shuffle_selected_actions,
                assign_enemy_turn_priorities,
                queue_random_action.after(crate::actions::target::update_front_can_target),
            )
                .chain(),
        )
        .add_observer(target_random_unit);
    }
}

#[derive(Component, Default)]
pub struct RandomAi;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnemyTurnPriority(pub u32);

pub fn assign_enemy_turn_priorities(
    mut commands: Commands,
    unit_query: Query<(Entity, &OwnsAction), With<RandomAi>>,
    available_query: Query<(), With<AvailableAction>>,
) {
    let mut available_units = unit_query
        .iter()
        .filter(|(_, owns_actions)| {
            owns_actions
                .iter()
                .any(|e_action| available_query.contains(e_action))
        })
        .map(|(e_unit, _)| e_unit)
        .collect::<Vec<_>>();

    available_units.shuffle(&mut rand::rng());

    for (priority, e_unit) in available_units.into_iter().enumerate() {
        commands
            .entity(e_unit)
            .insert(EnemyTurnPriority(priority as u32));
    }
}

pub fn queue_random_action(
    mut commands: Commands,
    unit_query: Query<&OwnsAction, With<RandomAi>>,
    available_query: Query<(), With<AvailableAction>>,
    action_query: Query<&Action>,
) {
    debug!("queueing");
    let mut rng = rand::rng();
    for owns_actions in unit_query {
        let actions = owns_actions
            .iter()
            .filter(|e_action| available_query.contains(*e_action))
            .sample(&mut rng, 1);

        let Some(e_action) = actions.first() else {
            info!("no actions in queue");
            continue;
        };

        info!(
            "selected action {:?}",
            action_query.get(*e_action).unwrap().name
        );

        commands.entity(*e_action).insert(QueuedAction);
    }
}

#[derive(Component, Debug)]
#[relationship(relationship_target = PlannedTargets)]
pub struct PlannedTarget(pub Entity);

#[derive(Component, Debug)]
#[relationship_target(relationship = PlannedTarget)]
pub struct PlannedTargets(Vec<Entity>);

#[derive(Component)]
pub struct RandomTargetAi;

pub fn target_random_unit(
    trigger: On<Add, QueuedAction>,
    mut commands: Commands,
    action_query: Query<(&Action, &CanTarget, &OwnedByUnit)>,
    unit_cell_query: Query<&OccupyingCell>,
    occupied_by_query: Query<&OccupiedByUnit>,
    global_transform_query: Query<&GlobalTransform>,
) {
    commands.entity(trigger.entity).log_components();
    let Ok((action, can_target, OwnedByUnit(e_unit))) = action_query.get(trigger.entity) else {
        return;
    };

    info!("selecting random target for {:?}", action.name);

    let mut rng = rand::rng();
    let Some(e_target) = can_target.cells.iter().copied().choose(&mut rng) else {
        info!("no targettable cells");
        return;
    };

    let Ok(OccupyingCell(e_owner_cell)) = unit_cell_query.get(*e_unit) else {
        warn!("action owner is not occupying a cell");
        return;
    };
    let Ok(owner_transform) = global_transform_query.get(*e_owner_cell) else {
        warn!("action owner's cell has no global transform");
        return;
    };
    let Ok(target_transform) = global_transform_query.get(e_target) else {
        warn!("target cell has no global transform");
        return;
    };
    let Ok(e_target_unit) = occupied_by_query.get(e_target).map(OccupiedByUnit::get) else {
        warn!("target cell is not occupied by a unit");
        return;
    };

    let curve = curve_between_cells(owner_transform, target_transform);

    commands.spawn((
        Director {
            curve,
            width: 0.5,
            tiling_distance: 1.0,
        },
        CellDirectorStart(*e_unit),
        CellDirectorEnd(e_target_unit),
        Highlighter::Red,
    ));
    commands
        .entity(trigger.entity)
        .insert(PlannedTarget(e_target));
}
