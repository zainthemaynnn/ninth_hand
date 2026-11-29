#![feature(more_float_constants)]
#![feature(vec_try_remove)]
#![feature(const_trait_impl)]

use bevy::{
    color::palettes::css::SILVER,
    gltf::{GltfPlugin, convert_coordinates::GltfConvertCoordinates},
    post_process::bloom::Bloom,
    prelude::*,
};
use bevy_hanabi::prelude::*;
use bevy_tweening::TweeningPlugin;

use crate::{
    actions::action::{ActionBehavior, ActionPlugin, OwnedByUnit},
    asset::{GameState, NineAssetPlugin},
    character::{
        CharacterPlugins, animus::Animus, carty::Carty, fractal::Fractal, grease::Grease,
        impi::Impi, nine::Nine, presence::Presence, symmetra::Symmetra,
    },
    damage::DamagePlugin,
    dialogue::{Dialogue, DialogueEvent, DialogueNext, DialoguePlugin},
    director::DirectorPlugin,
    enemy::{EnemyPlugin, mortal::Mortal},
    field::{FieldPlugin, HexCoord, load_field},
    status::StatusPlugin,
    turn::{Cpu, Player, TurnPlugin},
    ui::NineUiPlugin,
    unit::UnitPlugin,
};

pub mod actions;
pub mod asset;
pub mod character;
pub mod damage;
pub mod dialogue;
pub mod director;
pub mod enemy;
pub mod field;
pub mod status;
pub mod systems;
pub mod turn;
pub mod ui;
pub mod unit;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(GltfPlugin {
                convert_coordinates: GltfConvertCoordinates {
                    rotate_scene_entity: true,
                    rotate_meshes: false,
                },
                ..default()
            }),
            HanabiPlugin,
            NineAssetPlugin,
            FieldPlugin,
            UnitPlugin,
            ActionPlugin,
            TweeningPlugin,
            MeshPickingPlugin,
            TurnPlugin,
            NineUiPlugin,
            DamagePlugin,
            DialoguePlugin,
            EnemyPlugin,
            StatusPlugin,
            DirectorPlugin,
        ))
        .add_plugins((CharacterPlugins,))
        .insert_resource(MeshPickingSettings {
            require_markers: true,
            ray_cast_visibility: RayCastVisibility::Any,
        })
        .add_systems(
            OnEnter(GameState::InGame),
            (
                (|| {
                    (
                        Transform::from_xyz(0.0, 0.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
                        field_coords(),
                    )
                })
                .pipe(load_field::<Player>),
                (|| {
                    (
                        Transform::from_xyz(0.0, 0.0, -20.0).looking_at(Vec3::ZERO, Vec3::Y),
                        field_coords(),
                    )
                })
                .pipe(load_field::<Cpu>),
                crate::unit::spawn_at_location::<Nine, Player>(HexCoord::new(0, 0))
                    .pipe(character::nine::spawn_with_hand),
                crate::unit::spawn_at_location::<Symmetra, Player>(HexCoord::new(2, -1)).pipe(
                    |e_symmetra: In<Result<Entity>>, mut commands: Commands| {
                        commands
                            .entity(*e_symmetra.as_ref().unwrap())
                            .observe(character::symmetra::setup_symmetra_model);
                    },
                ),
                crate::unit::spawn_at_location::<Impi, Player>(HexCoord::new(-2, 1))
                    .pipe(|_in: In<Result<Entity>>| {}),
                crate::unit::spawn_at_location::<Animus, Player>(HexCoord::new(-2, -1))
                    .pipe(|_in: In<Result<Entity>>| {}),
                crate::unit::spawn_at_location::<Grease, Player>(HexCoord::new(2, -3))
                    .pipe(|_in: In<Result<Entity>>| {}),
                crate::unit::spawn_at_location::<Presence, Player>(HexCoord::new(-1, -3))
                    .pipe(character::presence::spawn_presence_smoke),
                crate::unit::spawn_at_location::<Carty, Player>(HexCoord::new(0, -2))
                    .pipe(character::carty::spawn_flame),
                crate::unit::spawn_at_location::<Fractal, Player>(HexCoord::new(1, -4))
                    .pipe(character::fractal::spawn_fractal_head),
                crate::unit::spawn_at_location::<Mortal, Cpu>(HexCoord::new(1, -1))
                    .pipe(|_in: In<Result<Entity>>| {}),
                crate::unit::spawn_at_location::<Mortal, Cpu>(HexCoord::new(0, -3))
                    .pipe(|_in: In<Result<Entity>>| {}),
                entry.before(actions::card::set_action_bar),
            )
                .chain(),
        )
        .run();
}

fn field_coords() -> Vec<HexCoord> {
    vec![
        HexCoord::new(-3, 1),
        HexCoord::new(-3, 0),
        HexCoord::new(-3, -1),
        HexCoord::new(-3, -2),
        HexCoord::new(-2, 1),
        HexCoord::new(-2, 0),
        HexCoord::new(-2, -1),
        HexCoord::new(-2, -2),
        HexCoord::new(-1, 0),
        HexCoord::new(-1, -1),
        HexCoord::new(-1, -2),
        HexCoord::new(-1, -3),
        HexCoord::new(0, 0),
        HexCoord::new(0, -1),
        HexCoord::new(0, -2),
        HexCoord::new(0, -3),
        HexCoord::new(1, -1),
        HexCoord::new(1, -2),
        HexCoord::new(1, -3),
        HexCoord::new(1, -4),
        HexCoord::new(2, -1),
        HexCoord::new(2, -2),
        HexCoord::new(2, -3),
        HexCoord::new(2, -4),
        HexCoord::new(3, -2),
        HexCoord::new(3, -3),
        HexCoord::new(3, -4),
        HexCoord::new(3, -5),
    ]
}

fn entry(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut dialogue_assets: ResMut<Assets<Dialogue>>,
    mut dialogue_events: MessageWriter<DialogueEvent>,
    mortal_query: Query<Entity, With<Mortal>>,
    nine_query: Single<Entity, With<Nine>>,
    symmetra_query: Single<Entity, With<Symmetra>>,
    impi_query: Single<Entity, With<Impi>>,
    animus_query: Single<Entity, With<Animus>>,
) {
    info!("entry");

    commands.spawn((
        PointLight {
            shadow_maps_enabled: true,
            intensity: 10_000_000.,
            range: 100.0,
            shadow_depth_bias: 0.2,
            ..default()
        },
        Transform::from_xyz(8.0, 16.0, 8.0),
    ));

    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(50.0, 50.0).subdivisions(10))),
        MeshMaterial3d(materials.add(Color::from(SILVER))),
        Transform::from_translation(Vec3::new(0.0, -1.0, 0.0)),
    ));

    commands.spawn((
        Camera3d::default(),
        Bloom::default(),
        MeshPickingCamera,
        Transform::from_xyz(24.0, 24.0, 0.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let mut mortals = mortal_query.iter();
    let e_mortal = mortals.next().unwrap();
    let e_mortal2 = mortals.next().unwrap();

    let e_nine = nine_query.into_inner();

    commands
        .spawn((crate::enemy::mortal::Punch, OwnedByUnit(e_mortal)))
        .with_children(|parent| {
            parent.spawn(crate::enemy::mortal::Punch::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::enemy::mortal::Punch, OwnedByUnit(e_mortal2)))
        .with_children(|parent| {
            parent.spawn(crate::enemy::mortal::Punch::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::character::nine::Crush, OwnedByUnit(e_nine)))
        .with_children(|parent| {
            parent.spawn(crate::character::nine::Crush::play().with_entity(parent.target_entity()));
        });
    commands
        .spawn((crate::character::nine::Slap, OwnedByUnit(e_nine)))
        .with_children(|parent| {
            parent.spawn(crate::character::nine::Slap::play().with_entity(parent.target_entity()));
        });

    let e_symmetra = symmetra_query.into_inner();

    commands
        .spawn((
            crate::character::symmetra::SummonRedGlyph,
            OwnedByUnit(e_symmetra),
        ))
        .with_children(|parent| {
            parent.spawn(
                crate::character::symmetra::SummonRedGlyph::play()
                    .with_entity(parent.target_entity()),
            );
        });

    commands
        .spawn((
            crate::character::symmetra::SummonBlueGlyph,
            OwnedByUnit(e_symmetra),
        ))
        .with_children(|parent| {
            parent.spawn(
                crate::character::symmetra::SummonBlueGlyph::play()
                    .with_entity(parent.target_entity()),
            );
        });

    commands
        .spawn((
            crate::character::symmetra::SummonGreenGlyph,
            OwnedByUnit(e_symmetra),
        ))
        .with_children(|parent| {
            parent.spawn(
                crate::character::symmetra::SummonGreenGlyph::play()
                    .with_entity(parent.target_entity()),
            );
        });

    let e_impi = impi_query.into_inner();

    commands
        .spawn((crate::character::impi::Poke, OwnedByUnit(e_impi)))
        .with_children(|parent| {
            parent.spawn(crate::character::impi::Poke::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::character::impi::Poke, OwnedByUnit(e_impi)))
        .with_children(|parent| {
            parent.spawn(crate::character::impi::Poke::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::character::impi::Poke, OwnedByUnit(e_impi)))
        .with_children(|parent| {
            parent.spawn(crate::character::impi::Poke::play().with_entity(parent.target_entity()));
        });

    let e_animus = animus_query.into_inner();

    commands
        .spawn((crate::character::animus::Smash, OwnedByUnit(e_animus)))
        .with_children(|parent| {
            parent
                .spawn(crate::character::animus::Smash::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::character::animus::Smash, OwnedByUnit(e_animus)))
        .with_children(|parent| {
            parent
                .spawn(crate::character::animus::Smash::play().with_entity(parent.target_entity()));
        });

    commands
        .spawn((crate::character::animus::Smash, OwnedByUnit(e_animus)))
        .with_children(|parent| {
            parent
                .spawn(crate::character::animus::Smash::play().with_entity(parent.target_entity()));
        });
}
