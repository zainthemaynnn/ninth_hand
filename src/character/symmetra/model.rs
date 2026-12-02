use bevy::{gltf::GltfMaterialName, prelude::*, world_serialization::WorldInstanceReady};
use bevy_asset_loader::prelude::*;
use bevy_tweening::AnimTarget;

use crate::unit::animation::{UnitAnimations, UnitAssetResource};
#[derive(AssetCollection, Resource)]
pub struct SymmetraAssets {
    #[asset(path = "gltf/symmetra.glb#Scene0")]
    pub symmetra: Handle<WorldAsset>,
    #[asset(path = "gltf/symmetra.glb#Material0/std")]
    pub cloak: Handle<StandardMaterial>,
    #[asset(path = "gltf/symmetra.glb#Animation0")]
    pub idle: Handle<AnimationClip>,
    #[asset(path = "audio/glyph.wav")]
    pub glyph: Handle<AudioSource>,
    #[asset(path = "img/font/frostbite/FROSTBITE-Narrow.ttf")]
    pub font: Handle<Font>,
    #[asset(path = "audio/voice/symmetra.wav")]
    pub voice: Handle<AudioSource>,
}

impl UnitAssetResource for SymmetraAssets {
    fn model_handle(&self) -> Handle<WorldAsset> {
        self.symmetra.clone()
    }

    fn font_handle(&self) -> Option<Handle<Font>> {
        Some(self.font.clone())
    }
}

#[derive(Component)]
pub struct SymmetraAnimations {
    pub idle: AnimationNodeIndex,
}

impl UnitAnimations for SymmetraAnimations {
    type Assets = SymmetraAssets;

    fn new(assets: &Self::Assets, graph: &mut AnimationGraph) -> Self {
        Self {
            idle: graph.add_clip(assets.idle.clone(), 1.0, graph.root),
        }
    }

    fn idle(&self) -> Option<Vec<AnimationNodeIndex>> {
        Some(vec![self.idle])
    }
}

#[derive(Component, Debug)]
pub struct Chroma(pub Entity);

pub fn setup_symmetra_model(
    trigger: On<WorldInstanceReady>,
    mut commands: Commands,
    children_query: Query<&Children>,
    name_query: Query<&GltfMaterialName>,
    material_query: Query<&MeshMaterial3d<StandardMaterial>>,
) {
    let e_cloak =
        crate::systems::find_named_material(trigger.entity, "cloak", &children_query, &name_query)
            .unwrap();
    let e_anim = commands
        .spawn(AnimTarget::asset(material_query.get(e_cloak).unwrap().id()))
        .id();
    commands.entity(trigger.entity).insert(Chroma(e_anim));
}

pub fn update_symmetra_color(
    assets: Res<SymmetraAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    info!("shift");
    let mut material = materials.get_mut(assets.cloak.id()).unwrap();
    material.base_color = Srgba::hex("#C23EA4").unwrap().into();
}
