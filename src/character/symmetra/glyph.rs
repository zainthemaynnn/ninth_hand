use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    platform::collections::HashMap,
    prelude::*,
};
use rand::RngExt;

use crate::{
    actions::{
        action::{Action, SelectedAction, Unplayable},
        target::{CanTarget, Target, Targettable},
    },
    character::symmetra::model::SymmetraAssets,
    damage::{Damage, DamageEvent, DamageVariant},
    field::{FieldCell, HighlightedCell, Highlighter, OccupiedByUnit},
    turn::TurnState,
};

#[derive(Component, Debug)]
#[require(FieldCell)]
pub struct Glyph {
    pub owner: Entity,
    pub color: GlyphColor,
}

#[derive(Component, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum GlyphColor {
    Red,
    Blue,
    Green,
}

impl GlyphColor {
    pub const fn damage_variant(&self) -> DamageVariant {
        match self {
            Self::Red => DamageVariant::Heat,
            Self::Blue => DamageVariant::Cold,
            Self::Green => DamageVariant::Plague,
        }
    }

    pub const fn shape_n(&self) -> u32 {
        match self {
            Self::Red => 4,
            Self::Blue => 32,
            Self::Green => 3,
        }
    }
}

impl Glyph {
    fn damage(&self) -> Damage {
        Damage {
            value: 1.0,
            ty: self.color.damage_variant(),
            source: None,
        }
    }
}

pub fn glyph_on_cell_enter(
    trigger: On<Add, OccupiedByUnit>,
    mut commands: Commands,
    cell_query: Query<(Entity, &Glyph, &OccupiedByUnit)>,
    mut damage_events: MessageWriter<DamageEvent>,
    assets: Res<SymmetraAssets>,
) {
    let Ok((e_glyph, glyph, occupied_by)) = cell_query.get(trigger.entity) else {
        return;
    };

    let mut damage = glyph.damage();
    damage.source = Some(glyph.owner);

    damage_events.write(DamageEvent {
        damage,
        target: occupied_by.iter().next().unwrap(),
    });

    commands.entity(e_glyph).insert((
        AudioPlayer::new(assets.glyph.clone()),
        PlaybackSettings::REMOVE,
    ));
}

#[derive(Resource)]
pub struct HexGlow(pub Handle<Mesh>);

impl FromWorld for HexGlow {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let polygon = RegularPolygon::new(0.5, 6);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut colors = Vec::new();

        for (i, point) in polygon.vertices(0.0).into_iter().enumerate() {
            vertices.push(point.extend(0.0));
            vertices.push(point.extend(-1.0));

            indices.push(i as u32 * 2);
            indices.push(i as u32 * 2 + 1);

            colors.push([1.0, 1.0, 1.0, 1.0]);
            colors.push([1.0, 1.0, 1.0, 0.0]);
        }

        indices.push(0u32);
        indices.push(1u32);

        colors.push([1.0, 1.0, 1.0, 1.0]);
        colors.push([1.0, 1.0, 1.0, 0.0]);

        let mesh = Mesh::new(
            PrimitiveTopology::TriangleStrip,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));

        let hex_glow = meshes.add(mesh);
        Self(hex_glow)
    }
}

pub fn render_glyphs(
    trigger: On<Add, Glyph>,
    mut commands: Commands,
    glyphs: Query<&Glyph>,
    hex_glow: Res<HexGlow>,
    glyph_visuals: Res<GlyphVisuals>,
) {
    let Ok(glyph) = glyphs.get(trigger.entity) else {
        return;
    };
    let (mesh, material) = glyph_visuals.0.get(&glyph.color).unwrap();
    info!("spawning glyph");
    commands.entity(trigger.entity).with_children(|parent| {
        parent.spawn((Mesh3d(hex_glow.0.clone()), MeshMaterial3d(material.clone())));
        parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
    });
}

#[derive(Resource)]
pub struct GlyphVisuals(pub HashMap<GlyphColor, (Handle<Mesh>, Handle<StandardMaterial>)>);

impl FromWorld for GlyphVisuals {
    fn from_world(world: &mut World) -> Self {
        let mut visuals = HashMap::new();
        let colors = [GlyphColor::Red, GlyphColor::Green, GlyphColor::Blue];
        let mut pending = Vec::new();
        {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            for color in colors {
                let inner = RegularPolygon::new(0.25, color.shape_n());
                let outer = RegularPolygon::new(0.35, color.shape_n());
                let mut vertices = Vec::new();
                let mut indices = Vec::new();
                let rot = rand::rng().random_range(0.0..std::f32::consts::PI);
                for (i, (p0, p1)) in inner
                    .vertices(rot)
                    .into_iter()
                    .zip(outer.vertices(rot))
                    .enumerate()
                {
                    vertices.push(p0.extend(0.01));
                    vertices.push(p1.extend(0.01));
                    indices.push(i as u32 * 2);
                    indices.push(i as u32 * 2 + 1);
                }
                indices.extend([0, 1]);
                let mesh = meshes.add(
                    Mesh::new(
                        PrimitiveTopology::TriangleStrip,
                        RenderAssetUsages::default(),
                    )
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
                    .with_inserted_indices(Indices::U32(indices)),
                );
                pending.push((color, mesh));
            }
        }
        {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            for (color, mesh) in pending {
                let material = materials.add(StandardMaterial {
                    base_color: color.damage_variant().color(),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    cull_mode: None,
                    ..Default::default()
                });
                visuals.insert(color, (mesh, material));
            }
        }
        Self(visuals)
    }
}

pub fn derender_glyphs(trigger: On<Remove, Glyph>, mut commands: Commands) {
    // TODO: despawn specifically this child I'm too lazy to write it
    commands.entity(trigger.entity).despawn_children();
}

#[derive(Component, Default)]
#[require(CanTarget)]
pub struct GlyphTarget;

// bypasses `Unplayable`
pub fn update_glyph_can_target(
    mut action_query: Query<&mut CanTarget, (With<GlyphTarget>, With<GlyphCost>)>,
    glyph_query: Query<Entity, (With<FieldCell>, With<Glyph>)>,
) {
    let glyph_cells = glyph_query.iter().collect::<Vec<_>>();
    for mut can_target in &mut action_query {
        can_target.cells.clone_from(&glyph_cells);
    }
}

#[derive(Component, Debug)]
#[require(Unplayable, GlyphTarget)]
pub struct GlyphCost {
    pub cost: HashMap<GlyphColor, u32>,
    pub paid: HashMap<GlyphColor, u32>,
}

impl GlyphCost {
    pub fn new(cost: HashMap<GlyphColor, u32>) -> Self {
        Self {
            cost,
            paid: HashMap::from([
                (GlyphColor::Red, 0),
                (GlyphColor::Blue, 0),
                (GlyphColor::Green, 0),
            ]),
        }
    }

    pub fn fulfilled(&self) -> bool {
        self.paid
            .iter()
            .all(|(k, v)| self.cost.get(k).unwrap_or(&0) <= v)
    }

    pub fn pay(&mut self, color: GlyphColor, amount: u32) {
        self.paid.entry(color).and_modify(|v| {
            *v = u32::min(*self.cost.get(&color).unwrap(), *v + amount);
        });
    }
}

pub fn spend_glyphcost(
    trigger: On<Add, Target>,
    mut commands: Commands,
    cell_query: Query<(Entity, &Glyph)>,
    state: Res<State<TurnState>>,
    mut action_query: Query<
        (Entity, &Action, &mut GlyphCost),
        (With<SelectedAction>, With<GlyphTarget>),
    >,
) {
    if *state.get() != TurnState::Player {
        return;
    }

    let Ok((e_action, action, mut glyph_cost)) = action_query.single_mut() else {
        return;
    };

    let Ok((e_cell, glyph)) = cell_query.get(trigger.entity) else {
        return;
    };

    info!("spent glyph {:?} on {:?}", glyph, action.name);
    glyph_cost.pay(glyph.color, 1);
    commands
        .entity(e_cell)
        .remove::<(Glyph, Targettable, HighlightedCell, Highlighter)>();

    if glyph_cost.fulfilled() {
        info!("glyphcost action available {:?}", action.name);
        commands
            .entity(e_action)
            .remove::<(Unplayable, GlyphTarget)>()
            .insert(SelectedAction);
    }
}
