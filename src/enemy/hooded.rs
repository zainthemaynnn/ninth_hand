use bevy::prelude::*;
use bevy_asset_loader::prelude::*;

use crate::{
    actions::{
        action::{Action, ActionBehavior, ActionType, OwnedByUnit, Played},
        tags::{self, *},
        target::Target,
    },
    damage::{Damage, DamageEvent, DamageVariant, Health, HealthCap},
    enemy::ai::RandomAi,
    field::OccupiedByUnit,
    turn::Cpu,
    unit::{
        Unit, UnitDesc,
        animation::UnitType,
        animation::{UnitAnimations, UnitAssetResource},
    },
};

#[derive(AssetCollection, Resource)]
pub struct HoodedAssets {
    #[asset(path = "gltf/enemy/mortal.glb#Scene3")]
    pub mortal: Handle<WorldAsset>,
    #[asset(path = "gltf/enemy/mortal.glb#Animation3")]
    pub idle: Handle<AnimationClip>,
    #[asset(path = "gltf/enemy/mortal.glb#Animation2")]
    pub melee: Handle<AnimationClip>,
    #[asset(path = "gltf/enemy/mortal.glb#Animation0")]
    pub cast: Handle<AnimationClip>,
}

#[derive(Component, Default)]
#[require(
    Unit,
    Cpu,
    UnitDesc {
        name: "Hooded mortal",
        passive: "If targeted, will sidestep one cell to the left. Once per turn.",
        flavor: "These are the weirdest goblins I've ever seen.",
    },
    Health(999.0),
    HealthCap(999.0),
    RandomAi,
)]
pub struct Hooded;

impl UnitAssetResource for HoodedAssets {
    fn model_handle(&self) -> Handle<WorldAsset> {
        self.mortal.clone()
    }
}

#[derive(Component)]
pub struct HoodedAnimations {
    pub idle: AnimationNodeIndex,
    pub melee: AnimationNodeIndex,
    pub cast: AnimationNodeIndex,
}

impl UnitAnimations for HoodedAnimations {
    type Assets = HoodedAssets;

    fn new(assets: &Self::Assets, graph: &mut AnimationGraph) -> Self {
        Self {
            idle: graph.add_clip(assets.idle.clone(), 1.0, graph.root),
            melee: graph.add_clip(assets.melee.clone(), 1.0, graph.root),
            cast: graph.add_clip(assets.cast.clone(), 1.0, graph.root),
        }
    }

    fn idle(&self) -> Option<Vec<AnimationNodeIndex>> {
        Some(vec![self.idle])
    }

    fn melee(&self) -> Option<AnimationNodeIndex> {
        Some(self.melee)
    }

    fn cast(&self) -> Option<AnimationNodeIndex> {
        Some(self.cast)
    }
}

impl UnitType for Hooded {
    type ModelResource = HoodedAssets;
    type Animations = HoodedAnimations;
}

#[derive(Component)]
#[require(
    Action { name: "Arrow", description: "BSH 5" },
    ActionType = ActionType::Cast,
    tags::Damage,
    FrontTarget,
    SingleTarget,
    LineOfSight,
)]
pub struct Arrow;

impl ActionBehavior for Arrow {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             action_query: Query<&OwnedByUnit>,
             target_query: Single<&OccupiedByUnit, With<Target>>,
             mut damage_events: MessageWriter<DamageEvent>| {
                let e_unit = action_query.get(trigger.entity).unwrap().0;
                let occupied_by = target_query.into_inner();
                let e_enemy = occupied_by.iter().next().unwrap();

                damage_events.write(DamageEvent {
                    damage: Damage {
                        ty: DamageVariant::Bash,
                        value: 5.0,
                        source: Some(e_unit),
                    },
                    target: e_enemy,
                });
            },
        )
    }
}
