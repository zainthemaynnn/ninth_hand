use bevy::prelude::*;

use crate::{
    actions::{
        action::{Action, OwnedByUnit, Played, SelectedAction, Unplayable},
        tags::{CellTarget, FrontTarget, HasSecondaryTarget, PatternTarget},
    },
    field::{Field, HexCoord, HighlightedCell, Highlighter, OccupyingCell},
    turn::{Cpu, Rival, TurnState},
    unit::Unit,
};

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
#[require(HighlightedCell { ty: Highlighter::Red })]
pub struct Targettable;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
#[require(HighlightedCell { ty: Highlighter::Yellow })]
pub struct SecondTargettable;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
#[require(HighlightedCell { ty: Highlighter::Blue })]
pub struct ActiveUnitCell;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct Target;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct SecondaryTarget;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
#[require(HighlightedCell { ty: Highlighter::Gray })]
pub struct Untargettable;

#[derive(Component, Debug, Default)]
pub struct CanTarget {
    pub cells: Vec<Entity>,
}

#[derive(Component)]
pub struct PatternTargetOrigin;

#[derive(Component)]
pub struct PatternPreviewHidden(Highlighter);

#[derive(Component)]
pub struct PatternPreviewAdded;

fn sync_targettable(
    commands: &mut Commands,
    previous: &[Entity],
    current: &[Entity],
    targettable_query: &Query<(), With<Targettable>>,
) {
    for &e_old in previous.iter().filter(|e_old| !current.contains(e_old)) {
        commands
            .entity(e_old)
            .remove::<(Targettable, HighlightedCell)>();
    }
    for &e_cell in current
        .iter()
        .filter(|e_cell| !targettable_query.contains(**e_cell))
    {
        commands.entity(e_cell).insert(Targettable);
    }
}

pub fn update_front_can_target(
    mut commands: Commands,
    mut action_query: Query<
        (&mut CanTarget, Option<&SelectedAction>),
        (With<FrontTarget>, Without<Unplayable>),
    >,
    enemy_query: Query<&OccupyingCell, (With<Unit>, With<Rival>)>,
    cell_query: Query<(Entity, &HexCoord)>,
    targettable_query: Query<(), With<Targettable>>,
) {
    let enemy_positions = enemy_query
        .iter()
        .filter_map(|OccupyingCell(e_cell)| {
            cell_query
                .get(*e_cell)
                .ok()
                .map(|(e_cell, coord)| (e_cell, coord.row()))
        })
        .collect::<Vec<_>>();

    let front_cells = if let Some(front_row) = enemy_positions.iter().map(|(_, row)| *row).max() {
        enemy_positions
            .into_iter()
            .filter_map(|(e_cell, row)| (row == front_row).then_some(e_cell))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    for (mut can_target, selected) in &mut action_query {
        if selected.is_some() {
            sync_targettable(
                &mut commands,
                &can_target.cells,
                &front_cells,
                &targettable_query,
            );
        }
        can_target.cells.clone_from(&front_cells);
    }
}

pub fn update_cell_can_target(
    mut commands: Commands,
    mut action_query: Query<
        (&mut CanTarget, Option<&SelectedAction>),
        (With<CellTarget>, Without<Unplayable>),
    >,
    field: Option<Res<Field<Cpu>>>,
    targettable_query: Query<(), With<Targettable>>,
) {
    let cells = field
        .map(|field| field.cells.values().copied().collect::<Vec<_>>())
        .unwrap_or_default();

    for (mut can_target, selected) in &mut action_query {
        if selected.is_some() {
            sync_targettable(&mut commands, &can_target.cells, &cells, &targettable_query);
        }
        can_target.cells.clone_from(&cells);
    }
}

pub fn update_secondary_can_target(
    mut commands: Commands,
    mut action_query: Query<
        &mut CanTarget,
        (
            With<SelectedAction>,
            With<HasSecondaryTarget>,
            Without<Unplayable>,
        ),
    >,
    field: Option<Res<Field<Cpu>>>,
    target_query: Query<&HexCoord, With<Target>>,
) {
    let cells = field.and_then(|field| {
        target_query
            .single()
            .ok()
            .map(|coord| field.all_adjacent(*coord, HexCoord::DIRECTIONS.to_vec()))
    });

    for mut can_target in &mut action_query {
        if let Some(cells) = &cells {
            for e_old in can_target
                .cells
                .iter()
                .filter(|e_old| !cells.contains(e_old))
            {
                commands.entity(*e_old).remove::<SecondTargettable>();
            }
            can_target.cells.clone_from(cells);
            for &e_cell in cells {
                commands.entity(e_cell).insert(SecondTargettable);
            }
        } else {
            for e_old in can_target.cells.drain(..) {
                commands.entity(e_old).remove::<SecondTargettable>();
            }
        }
    }
}

pub fn active_unit_target(
    trigger: On<Add, SelectedAction>,
    mut commands: Commands,
    action_query: Query<&OwnedByUnit>,
    unit_query: Query<&OccupyingCell>,
) {
    let Ok(OwnedByUnit(e_unit)) = action_query.get(trigger.entity) else {
        warn!("action has no owner");
        return;
    };

    let Ok(OccupyingCell(e_cell)) = unit_query.get(*e_unit) else {
        warn!("action owner not occupying cell");
        return;
    };

    commands.entity(*e_cell).insert(ActiveUnitCell);
    info!("highlighted selected action owner");
}

pub fn deselect_action_cells_on_deselect(
    _trigger: On<Remove, SelectedAction>,
    mut commands: Commands,
    highlighted_query: Query<Entity, With<HighlightedCell>>,
) {
    for e_cell in highlighted_query {
        commands.entity(e_cell).remove::<(
            HighlightedCell,
            Targettable,
            SecondTargettable,
            PatternTargetOrigin,
            PatternPreviewHidden,
            PatternPreviewAdded,
        )>();
    }
}

pub fn set_targettable(
    trigger: On<Insert, SelectedAction>,
    mut commands: Commands,
    tag_query: Query<(), With<CanTarget>>,
    can_target_query: Query<&CanTarget>,
) {
    if !tag_query.contains(trigger.entity) {
        return;
    }

    let Ok(can_target) = can_target_query.get(trigger.entity) else {
        return;
    };

    for &e_cell in &can_target.cells {
        commands.entity(e_cell).insert(Targettable);
    }
}

pub fn preview_pattern_on_hover(
    trigger: On<Pointer<Over>>,
    mut commands: Commands,
    selected_action_query: Query<&PatternTarget, With<SelectedAction>>,
    hovered_query: Query<(&HexCoord, Option<&Targettable>), With<crate::field::FieldCell>>,
    cell_query: Query<(
        Entity,
        &HexCoord,
        Option<&Targettable>,
        Option<&HighlightedCell>,
    )>,
) {
    let Ok(pattern) = selected_action_query.single() else {
        return;
    };
    let Ok((hovered_coord, Some(_))) = hovered_query.get(trigger.entity) else {
        return;
    };

    let affected = pattern
        .0
        .iter()
        .map(|offset| *hovered_coord + *offset)
        .collect::<std::collections::HashSet<_>>();

    for (e_cell, coord, targettable, highlighted) in &cell_query {
        if targettable.is_none() {
            continue;
        }

        let in_pattern = affected.contains(coord);
        if in_pattern && highlighted.is_none() {
            commands.entity(e_cell).insert((
                HighlightedCell {
                    ty: Highlighter::Red,
                },
                PatternPreviewAdded,
            ));
        } else if !in_pattern {
            if let Some(highlighted) = highlighted {
                commands
                    .entity(e_cell)
                    .insert(PatternPreviewHidden(highlighted.ty));
                commands.entity(e_cell).remove::<HighlightedCell>();
            }
        }
    }
}

pub fn restore_targetable_highlights_on_unhover(
    _trigger: On<Pointer<Out>>,
    mut commands: Commands,
    selected_action_query: Query<(), (With<PatternTarget>, With<SelectedAction>)>,
    hidden_query: Query<(Entity, &PatternPreviewHidden)>,
    added_query: Query<Entity, With<PatternPreviewAdded>>,
) {
    if selected_action_query.single().is_err() {
        return;
    }

    for (e_cell, hidden) in &hidden_query {
        commands
            .entity(e_cell)
            .insert(HighlightedCell { ty: hidden.0 });
        commands.entity(e_cell).remove::<PatternPreviewHidden>();
    }
    for e_cell in &added_query {
        commands
            .entity(e_cell)
            .remove::<(HighlightedCell, PatternPreviewAdded)>();
    }
}

pub fn add_target_on_click(
    trigger: On<Pointer<Click>>,
    mut commands: Commands,
    target_query: Query<&HexCoord, With<Targettable>>,
    selected_action_query: Query<&PatternTarget, With<SelectedAction>>,
    cell_query: Query<(Entity, &HexCoord), With<Targettable>>,
) {
    let Ok(selected_coord) = target_query.get(trigger.entity) else {
        return;
    };

    if let Ok(pattern) = selected_action_query.single() {
        let mut targets = Vec::new();
        for offset in &pattern.0 {
            let coord = *selected_coord + *offset;
            if let Some((e_cell, _)) = cell_query
                .iter()
                .find(|(_, cell_coord)| **cell_coord == coord)
            {
                if !targets.contains(&e_cell) {
                    targets.push(e_cell);
                }
            }
        }
        for &e_cell in &targets {
            commands.entity(e_cell).insert(Target);
        }
        if let Some(&e_origin) = targets.first() {
            // Trigger the action only after every pattern cell has Target.
            commands.entity(e_origin).insert(PatternTargetOrigin);
        }
    } else {
        commands.entity(trigger.entity).insert(Target);
    }
}

pub fn add_secondary_target_on_click(
    trigger: On<Pointer<Click>>,
    mut commands: Commands,
    target_query: Query<(), With<SecondTargettable>>,
) {
    let Ok(()) = target_query.get(trigger.entity) else {
        return;
    };

    commands.entity(trigger.entity).insert(SecondaryTarget);
}

pub fn play_primary_target_action(
    _trigger: On<Add, Target>,
    mut commands: Commands,
    state: Res<State<TurnState>>,
    action_query: Query<
        (Entity, &Action, Option<&PatternTarget>),
        (
            With<SelectedAction>,
            Without<HasSecondaryTarget>,
            Without<Unplayable>,
        ),
    >,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    if *state.get() != TurnState::Player {
        return;
    }

    let Ok((e_action, action, pattern)) = action_query.single() else {
        return;
    };

    if pattern.is_some() {
        return;
    }

    info!("playing primary target action {:?}", action.name);

    commands.trigger(Played { entity: e_action });
    next_state.set(TurnState::PlayerBusy);
}

pub fn play_pattern_target_action(
    _trigger: On<Add, PatternTargetOrigin>,
    mut commands: Commands,
    state: Res<State<TurnState>>,
    action_query: Query<
        (Entity, &Action),
        (
            With<SelectedAction>,
            With<PatternTarget>,
            Without<Unplayable>,
        ),
    >,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    if *state.get() != TurnState::Player {
        return;
    }

    let Ok((e_action, action)) = action_query.single() else {
        return;
    };

    info!("playing primary target action {:?}", action.name);

    commands.trigger(Played { entity: e_action });
    next_state.set(TurnState::PlayerBusy);
}

pub fn play_secondary_target_action(
    _trigger: On<Add, SecondaryTarget>,
    mut commands: Commands,
    state: Res<State<TurnState>>,
    action_query: Query<
        (Entity, &Action),
        (
            With<SelectedAction>,
            With<HasSecondaryTarget>,
            Without<Unplayable>,
        ),
    >,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    if *state.get() != TurnState::Player {
        return;
    }

    let Ok((e_action, action)) = action_query.single() else {
        return;
    };

    info!("playing secondary target action {:?}", action.name);

    commands.trigger(Played { entity: e_action });
    next_state.set(TurnState::PlayerBusy);
}
