use bevy::{mesh::ExtrusionBuilder, prelude::*};
use bevy_tweening::{
    AnimCompletedEvent, AnimTarget, RepeatCount, RepeatStrategy, Tween, TweenAnim,
    lens::TransformPositionLens,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    f32::consts::{FRAC_PI_2, FRAC_PI_6, PI, SQRT_3},
    marker::PhantomData,
    time::Duration,
};

use crate::{
    asset::{GameState, MaterialEmissiveLens},
    director::Director,
    systems::{enforce_one, insert_on_hover, toggle_insert_on_click, uninsert_on_unhover},
    turn::{Cpu, Player, Team, TurnHanger},
};

pub struct FieldPlugin;

impl Plugin for FieldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HexMesh>()
            .init_resource::<HighlighterMaterials>()
            .init_resource::<Field<Player>>()
            .init_resource::<Field<Cpu>>()
            .add_message::<MovementEvent>()
            .add_systems(
                OnEnter(GameState::AssetLoading),
                animate_highlighter_materials,
            )
            .add_systems(
                Update,
                (
                    run_movement_events,
                    tick_movement_stacks::<Player>,
                    tick_movement_stacks::<Cpu>,
                    update_cell_directors,
                )
                    .chain()
                    .run_if(in_state(GameState::InGame)),
            )
            .add_observer(toggle_insert_on_click::<SelectedCell, With<FieldCell>>)
            .add_observer(insert_on_hover::<HoveredCell, With<FieldCell>>)
            .add_observer(uninsert_on_unhover::<HoveredCell, With<FieldCell>>)
            .add_observer(enforce_one::<SelectedCell>)
            // not sure if this is still needed yet; might still be short periods where two exist
            // .add_observer(enforce_one::<HoveredCell>)
            .add_observer(animate_highlighted_cell)
            .add_observer(deanimate_dehighlighted_cell);
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HexCoord {
    pub q: i32,
    pub r: i32,
}

impl HexCoord {
    pub const DIRECTIONS: [Self; 6] = [
        Self { q: 1, r: 0 },
        Self { q: 1, r: -1 },
        Self { q: 0, r: -1 },
        Self { q: -1, r: 0 },
        Self { q: -1, r: 1 },
        Self { q: 0, r: 1 },
    ];

    pub const SEVEN: [Self; 7] = [
        Self { q: 0, r: 0 },
        Self { q: 1, r: 0 },
        Self { q: 1, r: -1 },
        Self { q: 0, r: -1 },
        Self { q: -1, r: 0 },
        Self { q: -1, r: 1 },
        Self { q: 0, r: 1 },
    ];

    pub fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    pub fn neighbor(&self, direction: HexCoord) -> Self {
        Self {
            q: self.q + direction.q,
            r: self.r + direction.r,
        }
    }

    pub fn p(&self) -> i32 {
        -self.q - self.r
    }

    pub fn row(&self) -> i32 {
        self.r.abs() - (self.q + 1) / 2
    }

    pub fn frac_row(&self) -> f32 {
        self.r.abs() as f32 - self.q as f32 / 2.0
    }

    pub fn directly_behind(&self, other: &HexCoord) -> bool {
        self.q == other.q && self.r < other.r
    }
}

impl std::ops::Add for HexCoord {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self {
            q: self.q + rhs.q,
            r: self.r + rhs.r,
        }
    }
}

impl<'a, 'b> std::ops::Add<&'b HexCoord> for &'a HexCoord {
    type Output = HexCoord;

    fn add(self, rhs: &'b HexCoord) -> Self::Output {
        HexCoord {
            q: self.q + rhs.q,
            r: self.r + rhs.r,
        }
    }
}

/// The `FieldCell` occupied by this unit.
#[derive(Component, Debug)]
#[relationship(relationship_target = OccupiedByUnit)]
pub struct OccupyingCell(pub Entity);

/// The `Unit` occupying this cell.
#[derive(Component, Debug)]
#[relationship_target(relationship = OccupyingCell)]
pub struct OccupiedByUnit(Entity);

/// Links a director to the unit that anchors the start of its curve.
#[derive(Component, Debug)]
#[relationship(relationship_target = CellDirectorStartAnchor)]
pub struct CellDirectorStart(pub Entity);

/// Directors anchored to this unit at their start point.
#[derive(Component, Debug)]
#[relationship_target(relationship = CellDirectorStart)]
pub struct CellDirectorStartAnchor(Vec<Entity>);

/// Links a director to the unit that anchors the end of its curve.
#[derive(Component, Debug)]
#[relationship(relationship_target = CellDirectorEndAnchor)]
pub struct CellDirectorEnd(pub Entity);

/// Directors anchored to this unit at their end point.
#[derive(Component, Debug)]
#[relationship_target(relationship = CellDirectorEnd)]
pub struct CellDirectorEndAnchor(Vec<Entity>);

pub(crate) fn curve_between_cells(
    start: &GlobalTransform,
    end: &GlobalTransform,
) -> CubicCurve<Vec3> {
    let start = start.translation() + Vec3::Y * 6.0;
    let end = end.translation() + Vec3::Y * 6.0;
    let arc_height = (end - start).length() * 0.2 + 0.5;

    CubicBezier::new([[
        start,
        start.lerp(end, 1.0 / 3.0) + Vec3::Y * arc_height,
        start.lerp(end, 2.0 / 3.0) + Vec3::Y * arc_height,
        end,
    ]])
    .to_curve()
    .unwrap()
}

pub(crate) fn update_cell_directors(
    mut directors: Query<(&mut Director, &CellDirectorStart, &CellDirectorEnd)>,
    unit_cells: Query<&OccupyingCell>,
    cell_transforms: Query<&GlobalTransform>,
) {
    for (mut director, CellDirectorStart(e_start_unit), CellDirectorEnd(e_end_unit)) in
        &mut directors
    {
        let (Ok(OccupyingCell(e_start_cell)), Ok(OccupyingCell(e_end_cell))) =
            (unit_cells.get(*e_start_unit), unit_cells.get(*e_end_unit))
        else {
            continue;
        };
        let (Ok(start), Ok(end)) = (
            cell_transforms.get(*e_start_cell),
            cell_transforms.get(*e_end_cell),
        ) else {
            continue;
        };

        director.curve = curve_between_cells(start, end);
    }
}

impl OccupiedByUnit {
    pub fn get(&self) -> Entity {
        self.0
    }
}

#[derive(Component, Default)]
#[require(HexCoord, Pickable)]
pub struct FieldCell;

#[derive(Resource)]
pub struct HexMesh(pub Handle<Mesh>);

impl FromWorld for HexMesh {
    fn from_world(world: &mut World) -> Self {
        let hex_2d = RegularPolygon::new(0.5, 6);
        let hex_mesh = ExtrusionBuilder::new(&hex_2d, -0.1);

        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let handle = meshes.add(hex_mesh);

        HexMesh(handle)
    }
}

#[derive(Component, Default)]
#[component(storage = "SparseSet")]
pub struct SelectedCell;

#[derive(Component, Default)]
#[component(storage = "SparseSet")]
pub struct HoveredCell;

#[derive(Component, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum Highlighter {
    #[default]
    White,
    Gray,
    Red,
    Blue,
    Green,
    Yellow,
}

impl Highlighter {
    pub const VALUES: [Self; 6] = [
        Self::White,
        Self::Gray,
        Self::Red,
        Self::Blue,
        Self::Green,
        Self::Yellow,
    ];
}

impl From<Highlighter> for LinearRgba {
    fn from(value: Highlighter) -> Self {
        match value {
            Highlighter::White => LinearRgba::WHITE,
            Highlighter::Gray => LinearRgba::gray(0.2),
            Highlighter::Red => LinearRgba::RED,
            Highlighter::Blue => LinearRgba::BLUE,
            Highlighter::Green => LinearRgba::GREEN,
            Highlighter::Yellow => LinearRgba::RED + LinearRgba::GREEN,
        }
    }
}

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct HighlightedCell {
    pub ty: Highlighter,
}

#[derive(Resource)]
pub struct HighlighterMaterials(pub HashMap<Highlighter, Handle<StandardMaterial>>);

impl FromWorld for HighlighterMaterials {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let _handle = materials.add(StandardMaterial::default());
        HighlighterMaterials(HashMap::from(
            Highlighter::VALUES.map(|v| (v, materials.add(StandardMaterial::default()))),
        ))
    }
}

/// Contains all the `FieldCell`s on the field, mapped by `HexCoord`.
#[derive(Resource)]
pub struct Field<T: Team> {
    pub cells: HashMap<HexCoord, Entity>,
    pub origin_transform: Transform,
    pub hex_radius: f32,
    pub phantom_data: PhantomData<T>,
}

impl<T: Team> Default for Field<T> {
    fn default() -> Self {
        Self {
            hex_radius: 2.0,
            cells: HashMap::default(),
            origin_transform: Transform::default().with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                PI,
                0.0,
                0.0,
            )),
            phantom_data: PhantomData::default(),
        }
    }
}

impl<T: Team> Field<T> {
    pub fn add_cell(&mut self, e_cell: Entity, position: HexCoord) {
        self.cells.insert(position, e_cell);
    }

    pub fn adjacent(&self, position: HexCoord, direction: HexCoord) -> Option<Entity> {
        self.cells.get(&(position + direction)).copied()
    }

    pub fn all_adjacent(&self, position: HexCoord, directions: Vec<HexCoord>) -> Vec<Entity> {
        let mut adj = Vec::new();
        for direction in directions {
            if let Some(e_cell) = self.cells.get(&(position + direction)) {
                adj.push(*e_cell);
            }
        }
        return adj;
    }

    /// Returns field cells reachable from `position` within `max_depth` steps.
    /// The starting cell is excluded from the result.
    pub fn get_bfs_cells(&self, position: HexCoord, max_depth: u32) -> Vec<Entity> {
        if max_depth == 0 {
            return Vec::new();
        }

        let mut visited = HashSet::from([position]);
        let mut queue = VecDeque::from([(position, 0_u32)]);
        let mut cells = Vec::new();

        while let Some((coord, depth)) = queue.pop_front() {
            if depth >= max_depth {
                continue;
            }

            for direction in HexCoord::DIRECTIONS {
                let neighbor = coord + direction;
                if !visited.insert(neighbor) {
                    continue;
                }

                if let Some(&e_cell) = self.cells.get(&neighbor) {
                    cells.push(e_cell);
                    queue.push_back((neighbor, depth + 1));
                }
            }
        }

        cells
    }

    pub fn to_world_space(&self, coord: HexCoord) -> Transform {
        self.origin_transform
            * Transform::from_xyz(
                self.hex_radius * 3. / 2. * coord.q as f32,
                0.0,
                self.hex_radius * (SQRT_3 / 2. * coord.q as f32 + SQRT_3 * coord.r as f32),
            )
    }

    pub fn transform_hex(&self, coord: HexCoord) -> Transform {
        self.to_world_space(coord)
            * Transform::default()
                .with_rotation(Quat::from_euler(EulerRot::XYZ, FRAC_PI_2, 0.0, FRAC_PI_6))
                .with_scale(Vec3::new(
                    self.hex_radius / 0.5 * 0.9,
                    self.hex_radius / 0.5 * 0.9,
                    1.0,
                ))
    }
}

pub fn load_field<T: Team>(
    In((tf, coords)): In<(Transform, Vec<HexCoord>)>,
    mut commands: Commands,
    mut field: ResMut<Field<T>>,
    hex_mesh: Res<HexMesh>,
) {
    field.origin_transform = tf;

    let h_mesh = &hex_mesh.0;
    for coord in &coords {
        let e_cell = commands
            .spawn((
                FieldCell,
                *coord,
                Mesh3d(h_mesh.clone()),
                MeshMaterial3d::<StandardMaterial>::default(),
                field.transform_hex(*coord),
            ))
            .id();
        field.add_cell(e_cell, *coord);
    }

    info!("loaded hex cells {:?}", &coords);
}

pub fn animate_highlighter_materials(mut commands: Commands, materials: Res<HighlighterMaterials>) {
    for (v, material) in materials.0.iter() {
        let selection_tween = Tween::new(
            EaseFunction::SineInOut,
            Duration::from_millis(1000),
            MaterialEmissiveLens {
                start: LinearRgba::BLACK,
                end: LinearRgba::from(*v),
            },
        )
        .with_repeat(RepeatCount::Infinite, RepeatStrategy::MirroredRepeat);

        commands.spawn((
            TweenAnim::new(selection_tween),
            AnimTarget::asset(material.id()),
        ));
    }
}

pub fn animate_highlighted_cell(
    trigger: On<Add, HighlightedCell>,
    mut commands: Commands,
    materials: Res<HighlighterMaterials>,
    highlight_query: Query<&HighlightedCell>,
) {
    let highlight = highlight_query.get(trigger.entity).unwrap();
    commands.entity(trigger.entity).insert(MeshMaterial3d::from(
        materials.0.get(&highlight.ty).unwrap().clone(),
    ));
}

pub fn deanimate_dehighlighted_cell(trigger: On<Remove, HighlightedCell>, mut commands: Commands) {
    commands
        .entity(trigger.entity)
        .insert(MeshMaterial3d::<StandardMaterial>::default());
}
#[derive(Message)]
pub struct MovementEvent {
    pub direction: HexCoord,
    pub target: Entity,
}

#[derive(Component)]
pub struct MovementStack {
    pub steps: Vec<HexCoord>,
    pub cooldown: Timer,
    pub is_animating: bool,
}

impl Default for MovementStack {
    fn default() -> Self {
        let mut cooldown = Timer::new(Duration::from_millis(250), TimerMode::Repeating);
        cooldown.pause();
        Self {
            steps: Vec::default(),
            cooldown,
            is_animating: false,
        }
    }
}

#[derive(Component, Clone, Copy)]
struct MovementTweenGroup {
    unit: Entity,
    destination: Entity,
    swapped_unit: Option<(Entity, Entity)>,
    remaining: usize,
}

pub fn run_movement_events(
    mut unit_query: Query<&mut MovementStack>,
    mut movement_events: MessageReader<MovementEvent>,
) {
    for MovementEvent {
        direction,
        target: e_unit,
    } in movement_events.read()
    {
        let mut movement_stack = unit_query.get_mut(*e_unit).unwrap();
        movement_stack.steps.push(*direction);
        movement_stack.cooldown.unpause();
    }
}

pub fn tick_movement_stacks<T: Team>(
    mut commands: Commands,
    field: Res<Field<T>>,
    time: Res<Time>,
    mut turn_hanger: Local<Option<Entity>>,
    unit_query: Query<(Entity, &OccupyingCell, &Transform), With<T>>,
    transform_query: Query<&Transform>,
    cell_query: Query<&HexCoord>,
    mut movement_stack_query: Query<&mut MovementStack>,
    occupied_by_query: Query<&OccupiedByUnit>,
) {
    let mut has_active_movement = false;

    for (e_unit, OccupyingCell(e_cell), transform) in unit_query {
        let Ok(mut movement_stack) = movement_stack_query.get_mut(e_unit) else {
            continue;
        };

        if movement_stack.is_animating {
            has_active_movement = true;
            continue;
        }

        if movement_stack.cooldown.is_paused() {
            continue;
        }

        // update movement only if timer is finished
        if !movement_stack.cooldown.tick(time.delta()).just_finished() {
            has_active_movement = true;
            continue;
        }

        // move to adjacent cell
        let coord = cell_query.get(*e_cell).unwrap();
        let Some(direction) = movement_stack.steps.try_remove(0) else {
            warn!("attempted to get move direction from empty stack; pausing");
            movement_stack.cooldown.pause();
            continue;
        };
        let Some(e_adj_cell) = field.adjacent(*coord, direction) else {
            warn!("attempted illegal move to {:?} + {:?}", coord, direction);
            if movement_stack.steps.is_empty() {
                movement_stack.cooldown.pause();
            } else {
                has_active_movement = true;
            }
            continue;
        };
        // swap adjacent unit
        // TODO: I considered not swapping the unit if it's also going to move
        // (i.e. everything in a row is moving in the same direction at once)
        // the corpse of this implementation is below.
        // however this causes issues if two enemies get pushed into a third
        // stationary one -- where does it go? for now I should design it
        // so that a unit never moves into another moving unit.

        let swapped_unit = occupied_by_query
            .get(e_adj_cell)
            .ok()
            .map(|occupied_by| (occupied_by.get(), *e_cell));

        let Ok(adjacent_coord) = cell_query.get(e_adj_cell) else {
            movement_stack.cooldown.pause();
            continue;
        };
        let start_position = transform.translation;
        let destination_position = field.to_world_space(*adjacent_coord).translation;
        let mut tween_targets = vec![(e_unit, start_position, destination_position)];
        if let Some((e_swapped_unit, e_swapped_destination)) = swapped_unit {
            let Ok(swapped_transform) = transform_query.get(e_swapped_unit) else {
                movement_stack.cooldown.pause();
                continue;
            };
            let Ok(swapped_coord) = cell_query.get(e_swapped_destination) else {
                movement_stack.cooldown.pause();
                continue;
            };
            tween_targets.push((
                e_swapped_unit,
                swapped_transform.translation,
                field.to_world_space(*swapped_coord).translation,
            ));
        }

        movement_stack.is_animating = true;
        movement_stack.cooldown.pause();
        has_active_movement = true;

        let e_group = commands
            .spawn((
                MovementTweenGroup {
                    unit: e_unit,
                    destination: e_adj_cell,
                    swapped_unit,
                    remaining: tween_targets.len(),
                },
                TurnHanger,
            ))
            .id();

        commands.entity(e_group).with_children(|parent| {
            for (e_moving_unit, start, end) in tween_targets {
                let group = e_group;
                parent
                    .spawn((
                        TweenAnim::new(Tween::new(
                            EaseFunction::QuadraticOut,
                            Duration::from_millis(300),
                            TransformPositionLens { start, end },
                        )),
                        AnimTarget::component::<Transform>(e_moving_unit),
                    ))
                    .observe(
                        move |_trigger: On<AnimCompletedEvent>,
                              mut commands: Commands,
                              mut group_query: Query<&mut MovementTweenGroup>,
                              mut movement_stack_query: Query<&mut MovementStack>| {
                            let Ok(mut movement_group) = group_query.get_mut(group) else {
                                return;
                            };
                            movement_group.remaining -= 1;
                            if movement_group.remaining > 0 {
                                return;
                            }
                            let movement_group = *movement_group;

                            commands
                                .entity(movement_group.unit)
                                .insert(OccupyingCell(movement_group.destination));
                            if let Some((e_swapped_unit, e_swapped_destination)) =
                                movement_group.swapped_unit
                            {
                                commands
                                    .entity(e_swapped_unit)
                                    .insert(OccupyingCell(e_swapped_destination));
                            }

                            if let Ok(mut stack) =
                                movement_stack_query.get_mut(movement_group.unit)
                            {
                                stack.is_animating = false;
                                if stack.steps.is_empty() {
                                    stack.cooldown.pause();
                                } else {
                                    stack.cooldown.unpause();
                                }
                            }

                            commands.entity(group).despawn();
                        },
                    );
            }
        });

        if movement_stack.steps.is_empty() {
            movement_stack.cooldown.pause();
        } else {
            has_active_movement = true;
        }
    }

    match (has_active_movement, *turn_hanger) {
        (true, None) => {
            *turn_hanger = Some(commands.spawn(TurnHanger).id());
        }
        (false, Some(e_hanger)) => {
            commands.entity(e_hanger).despawn();
            *turn_hanger = None;
        }
        _ => {}
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    pub fn adjacency() {
        let mut app = App::new();

        app.insert_resource(Field::<Player>::default());

        let coords = [
            HexCoord { q: 0, r: 0 },
            HexCoord { q: 1, r: 0 },
            HexCoord { q: 0, r: 1 },
            HexCoord { q: 3, r: 0 },
        ];

        for coord in coords {
            let e_cell = app.world_mut().spawn((coord,)).id();

            app.world_mut()
                .resource_mut::<Field<Player>>()
                .add_cell(e_cell, coord);
        }

        let field = app.world_mut().resource::<Field<Player>>();
        assert!(
            field
                .all_adjacent(coords[0], HexCoord::DIRECTIONS.to_vec())
                .len()
                == 2
        );
        assert!(
            field
                .all_adjacent(coords[1], HexCoord::DIRECTIONS.to_vec())
                .len()
                == 2
        );
        assert!(
            field
                .all_adjacent(coords[2], HexCoord::DIRECTIONS.to_vec())
                .len()
                == 2
        );
        assert!(
            field
                .all_adjacent(coords[3], HexCoord::DIRECTIONS.to_vec())
                .len()
                == 0
        );
    }
}
