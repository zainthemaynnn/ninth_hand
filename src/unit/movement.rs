use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;

use crate::{
    asset::GameState,
    field::{
        Field, FieldCell, HexCoord, HighlightedCell, Highlighter, MovementStack, OccupiedByUnit,
        OccupyingCell,
    },
    turn::{Player, TurnState},
};

pub struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(handle_movement_cell_click)
            .add_systems(
                OnEnter(TurnState::PlayerStart),
                refill_available_moves::<Player>,
            )
            .add_systems(
                OnEnter(TurnState::EnemySelect),
                refill_available_moves::<crate::turn::Cpu>,
            );
    }
}

/// The number of moves a unit gets at the start of its turn.
#[derive(Component)]
pub struct MoveCount {
    pub amount: u32,
}

/// The number of moves a unit can make.
#[derive(Component)]
pub struct AvailableMoves(pub u32);

impl Default for AvailableMoves {
    fn default() -> Self {
        Self(2)
    }
}

pub fn refill_available_moves<T: Component>(
    mut units: Query<(&mut AvailableMoves, &MoveCount), With<T>>,
) {
    for (mut available_moves, move_count) in &mut units {
        available_moves.0 = move_count.amount;
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
#[require(HighlightedCell { ty: Highlighter::Yellow })]
struct MovementCell(Entity);

fn handle_movement_cell_click(
    trigger: On<Pointer<Click>>,
    mut commands: Commands,
    game_state: Res<State<GameState>>,
    turn_state: Res<State<TurnState>>,
    player_field: Res<Field<Player>>,
    movement_cells: Query<Entity, With<MovementCell>>,
    clicked_cell: Query<
        (&HexCoord, Option<&OccupiedByUnit>, Option<&MovementCell>),
        With<FieldCell>,
    >,
    player_units: Query<(), With<Player>>,
    mut moving_unit: Query<(&mut MovementStack, &mut AvailableMoves, &OccupyingCell), With<Player>>,
    cell_coords: Query<&HexCoord>,
    occupied_by: Query<&OccupiedByUnit>,
) {
    if *game_state.get() != GameState::InGame || *turn_state.get() != TurnState::Player {
        return;
    }

    let Ok((coord, occupant, movement_cell)) = clicked_cell.get(trigger.entity) else {
        return;
    };

    let move_request = movement_cell.map(|MovementCell(e_unit)| (*e_unit, *coord));

    for e_cell in &movement_cells {
        commands
            .entity(e_cell)
            .remove::<(MovementCell, HighlightedCell)>();
    }

    if let Some((e_unit, destination)) = move_request {
        let Ok((mut stack, mut available_moves, OccupyingCell(e_start_cell))) =
            moving_unit.get_mut(e_unit)
        else {
            return;
        };
        if stack.is_animating || !stack.steps.is_empty() {
            return;
        }
        let Ok(start) = cell_coords.get(*e_start_cell) else {
            return;
        };
        let Some(path) = shortest_path(
            &player_field,
            *start,
            destination,
            available_moves.0,
            |e_cell| {
                occupied_by
                    .get(e_cell)
                    .is_ok_and(|occupant| !player_units.contains(occupant.get()))
            },
        ) else {
            return;
        };

        let move_count = path.len() as u32;
        if move_count == 0 || move_count > available_moves.0 {
            return;
        }

        let mut previous = *start;
        for next in path {
            stack
                .steps
                .push(HexCoord::new(next.q - previous.q, next.r - previous.r));
            previous = next;
        }
        available_moves.0 -= move_count;
        stack.cooldown.unpause();
        return;
    }

    let Some(occupant) = occupant else {
        return;
    };
    let Ok((_, available_moves, OccupyingCell(e_occupied_cell))) = moving_unit.get(occupant.get())
    else {
        return;
    };
    if *e_occupied_cell != trigger.entity {
        return;
    }

    for e_cell in player_field.get_bfs_cells(*coord, available_moves.0) {
        let Ok(destination) = cell_coords.get(e_cell) else {
            continue;
        };
        let reachable = shortest_path(
            &player_field,
            *coord,
            *destination,
            available_moves.0,
            |e_path_cell| {
                occupied_by
                    .get(e_path_cell)
                    .is_ok_and(|occupant| !player_units.contains(occupant.get()))
            },
        );
        if reachable.is_some() {
            commands.entity(e_cell).insert(MovementCell(occupant.get()));
        }
    }
}

fn shortest_path(
    field: &Field<Player>,
    start: HexCoord,
    target: HexCoord,
    max_depth: u32,
    is_blocked: impl Fn(Entity) -> bool,
) -> Option<Vec<HexCoord>> {
    if start == target || max_depth == 0 {
        return None;
    }

    let mut visited = HashSet::from([start]);
    let mut came_from = HashMap::new();
    let mut depths = HashMap::from([(start, 0_u32)]);
    let mut queue = VecDeque::from([start]);

    while let Some(current) = queue.pop_front() {
        let depth = depths[&current];
        if depth >= max_depth {
            continue;
        }

        for direction in HexCoord::DIRECTIONS {
            let neighbor = current + direction;
            if !visited.insert(neighbor) {
                continue;
            }
            let Some(&e_cell) = field.cells.get(&neighbor) else {
                continue;
            };
            if is_blocked(e_cell) {
                continue;
            }

            came_from.insert(neighbor, current);
            depths.insert(neighbor, depth + 1);
            if neighbor == target {
                let mut path = vec![target];
                let mut step = target;
                while step != start {
                    step = *came_from.get(&step)?;
                    if step != start {
                        path.push(step);
                    }
                }
                path.reverse();
                return Some(path);
            }
            queue.push_back(neighbor);
        }
    }

    None
}
