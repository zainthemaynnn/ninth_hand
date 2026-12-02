use std::{
    f32::consts::{FRAC_PI_3, FRAC_PI_6, PI, TAU},
    time::Duration,
};

use bevy::{
    animation::RepeatAnimation, ecs::relationship::Relationship, platform::collections::HashMap,
    prelude::*, world_serialization::WorldInstanceReady,
};
use bevy_asset_loader::prelude::*;
use bevy_hanabi::prelude::*;
use bevy_tweening::{
    AnimCompletedEvent, AnimTarget, Delay, Tween, TweenAnim, lens::TransformPositionLens,
};

use crate::{
    actions::{
        action::{Action, ActionBehavior, ActionType, Melee, MeleeImpact, OwnedByUnit, Played},
        tags::*,
        target::{SecondaryTarget, Target},
    },
    asset::{AnimatorEntity, AnimatorInitializer, GameState},
    damage::{Damage, DamageEvent, DamageVariant, Health, HealthCap, KillingSomething, Resist},
    field::{Field, HexCoord, MovementEvent, OccupiedByUnit, OccupyingCell},
    status::{Mark, Stacks},
    turn::{Cpu, Killed, Player, TurnHanger},
    unit::{
        Unit, UnitColor, UnitDesc, UnitPriority,
        animation::UnitType,
        animation::{UnitAnimations, UnitAssetResource},
    },
};

pub struct NinePlugin;

impl Plugin for NinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NineKillEffect>()
            .init_resource::<NineSmokeEffect>()
            .add_observer(kill_effect)
            .add_observer(animate_hand_on_melee)
            .add_systems(
                Update,
                (hand_follow_owner, reset_hand_to_rest_position).chain(),
            )
            .configure_loading_state(
                LoadingStateConfig::new(GameState::AssetLoading).load_collection::<NineAssets>(),
            );
    }
}

#[derive(AssetCollection, Resource)]
pub struct NineAssets {
    #[asset(path = "gltf/nine.glb")]
    pub nine: Handle<Gltf>,
    #[asset(path = "gltf/nine.glb#Scene0")]
    pub nine_model: Handle<WorldAsset>,
    #[asset(path = "gltf/nine.glb#Animation0")]
    pub idle: Handle<AnimationClip>,
    #[asset(path = "gltf/hand.glb#Scene0")]
    pub hand: Handle<WorldAsset>,
    #[asset(path = "gltf/hand.glb#Animation1")]
    pub hand_float: Handle<AnimationClip>,
    #[asset(path = "gltf/hand.glb#Animation2")]
    pub hand_roll: Handle<AnimationClip>,
    #[asset(path = "gltf/hand.glb#Animation0")]
    pub hand_fist: Handle<AnimationClip>,
    #[asset(path = "img/particles/kenney/PNG (Transparent)/circle_05.png")]
    pub smoke: Handle<Image>,
    #[asset(path = "img/font/monteiro-lobato-font/MonteiroLobato-4on9.ttf")]
    pub font: Handle<Font>,
    #[asset(path = "audio/voice/nine.wav")]
    pub voice: Handle<AudioSource>,
}

impl UnitAssetResource for NineAssets {
    fn model_handle(&self) -> Handle<WorldAsset> {
        self.nine_model.clone()
    }

    fn font_handle(&self) -> Option<Handle<Font>> {
        Some(self.font.clone())
    }
}

#[derive(Component)]
pub struct NineAnimations {
    pub idle: AnimationNodeIndex,
}

impl UnitAnimations for NineAnimations {
    type Assets = NineAssets;

    fn new(assets: &Self::Assets, graph: &mut AnimationGraph) -> Self {
        Self {
            idle: graph.add_clip(assets.idle.clone(), 1.0, graph.root),
        }
    }

    fn idle(&self) -> Option<Vec<AnimationNodeIndex>> {
        Some(vec![self.idle])
    }
}

#[derive(Component, Default)]
#[require(
    Unit,
    UnitPriority(0),
    Player,
    UnitDesc {
        name: "Nine",
        passive: "When killing an enemy, gets an additional action.",
        flavor: "MUAHAHAHAHA",
    },
    UnitColor(Srgba::hex("#FF0027").unwrap().into()),
    Health(10.0),
    HealthCap(10.0),
    Resist(HashMap::from([
        (DamageVariant::Abyssal, 0.5),
        (DamageVariant::Radiant, 2.0),
    ])),
)]
pub struct Nine;

impl UnitType for Nine {
    type ModelResource = NineAssets;
    type Animations = NineAnimations;
}

#[derive(Component, Debug, Clone)]
pub struct Hand {
    pub owner_offset: Transform,
    pub rest_position: Transform,
}

#[derive(Component)]
pub struct HandInMotion;

#[derive(Component, Debug)]
#[relationship(relationship_target = OwnsHand)]
pub struct HandOwnedBy(pub Entity);

#[derive(Component, Debug)]
#[relationship_target(relationship = HandOwnedBy)]
pub struct OwnsHand(Entity);

#[derive(Component)]
pub struct HandAnimationGraph {
    pub idle: Vec<AnimationNodeIndex>,
    pub fist: AnimationNodeIndex,
    pub fist_speed: f32,
}

const HAND_TRAVEL_TIME_MS: u64 = 600;
const HAND_IMPACT_PAUSE_MS: u64 = 100;
const HAND_IMPACT_TIME_MS: u64 = 100;
const HAND_RETURN_TIME_MS: u64 = 1000;
const HAND_CLOSED_DURATION_MS: u64 =
    HAND_TRAVEL_TIME_MS + HAND_IMPACT_PAUSE_MS + HAND_IMPACT_TIME_MS;

pub fn spawn_with_hand(
    In(e_nine_result): In<Result<Entity>>,
    mut commands: Commands,
    assets: Res<NineAssets>,
    clip_assets: Res<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Ok(e_nine) = e_nine_result else {
        return;
    };

    commands.entity(e_nine).observe(
        |trigger: On<WorldInstanceReady>,
         mut commands: Commands,
         children_query: Query<&Children>,
         name_query: Query<&Name>,
         smoke: Res<NineSmokeEffect>,
         assets: Res<NineAssets>| {
            let e_head = crate::systems::find_named_node(
                trigger.entity,
                "Cloak",
                &children_query,
                &name_query,
            )
            .unwrap();
            commands.entity(e_head).insert((
                ParticleEffect::new(smoke.0.clone()),
                EffectMaterial {
                    images: vec![assets.smoke.clone()],
                },
            ));
        },
    );

    let mut graph = AnimationGraph::new();
    let idle = graph.add_clip(assets.hand_float.clone(), 1.0, graph.root);
    let fist = graph.add_clip(assets.hand_fist.clone(), 1.0, graph.root);
    let roll = graph.add_clip(assets.hand_roll.clone(), 1.0, graph.root);
    let fist_duration = clip_assets
        .get(&assets.hand_fist)
        .expect("hand fist animation should be loaded")
        .duration();
    let fist_speed = fist_duration / Duration::from_millis(HAND_CLOSED_DURATION_MS).as_secs_f32();
    commands.spawn((
        Hand {
            owner_offset: Transform::from_xyz(0.0, 8.0, 4.0),
            rest_position: Transform::default(),
        },
        WorldAssetRoot(assets.hand.clone()),
        HandOwnedBy(e_nine),
        // Both clips are started by the initializer as the hand's idle animation.
        HandAnimationGraph {
            idle: vec![idle, roll],
            fist,
            fist_speed,
        },
        AnimatorInitializer {
            graph: graphs.add(graph),
            idle: Some(vec![idle, roll]),
        },
    ));
}

pub fn hand_follow_owner(
    mut hand_query: Query<(&mut Hand, &HandOwnedBy), With<Hand>>,
    unit_query: Query<&GlobalTransform>,
) {
    for (mut hand, owner) in hand_query.iter_mut() {
        let unit_tf = unit_query.get(owner.get()).unwrap();

        let target_affine = unit_tf.affine() * hand.owner_offset.compute_affine();
        hand.rest_position = Transform::from_matrix(target_affine.into());
    }
}

pub fn reset_hand_to_rest_position(
    mut hand_query: Query<
        (&Hand, &mut Transform, &AnimatorEntity, &HandAnimationGraph),
        Without<HandInMotion>,
    >,
    animator_query: Query<&AnimationPlayer>,
) {
    for (hand, mut transform, AnimatorEntity(e_animator), graph) in &mut hand_query {
        let Ok(animator) = animator_query.get(*e_animator) else {
            continue;
        };

        let has_non_idle_animation = animator
            .playing_animations()
            .any(|(animation, _)| !graph.idle.contains(animation));

        if !has_non_idle_animation {
            *transform = hand.rest_position;
        }
    }
}

#[derive(Component)]
#[require(
	Action { name: "Crush", description: "Damage 5 front" },
	ActionType = ActionType::Melee,
	Damage,
	FrontTarget,
	SingleTarget,
	LineOfSight,
)]
pub struct Crush;

fn animate_hand_on_melee(
    trigger: On<Melee>,
    mut commands: Commands,
    player_field: Res<Field<Player>>,
    cpu_field: Res<Field<Cpu>>,
    target_query: Query<&OccupiedByUnit, With<Target>>,
    target_unit_transforms: Query<&GlobalTransform>,
    hand_owner_query: Query<&OwnsHand>,
    mut hand_query: Query<(
        Entity,
        &Hand,
        &mut Transform,
        &HandAnimationGraph,
        &AnimatorEntity,
    )>,
    mut animator_query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let Ok(owns_hand) = hand_owner_query.get(trigger.entity) else {
        return;
    };
    let Ok(occupied_by) = target_query.single() else {
        return;
    };
    let e_enemy = occupied_by.get();
    let e_action = trigger.action;
    let Ok(target_tf) = target_unit_transforms.get(e_enemy) else {
        return;
    };

    let target_position = target_tf.translation();
    let target_front = target_tf.forward().as_vec3();
    let field_midpoint = player_field
        .origin_transform
        .translation
        .lerp(cpu_field.origin_transform.translation, 0.5);
    let field_axis = (cpu_field.origin_transform.translation
        - player_field.origin_transform.translation)
        .normalize();
    let front_dot = target_front.dot(field_axis);
    if front_dot.abs() <= f32::EPSILON {
        warn!("Melee target's forward direction is parallel to the field midpoint plane");
        return;
    }
    let front_distance = (field_midpoint - target_position).dot(field_axis) / front_dot;
    let impact_position = target_position + target_front * front_distance;

    let Ok((e_hand, hand, hand_tf, graph, AnimatorEntity(e_animator))) =
        hand_query.get_mut(owns_hand.0)
    else {
        return;
    };
    let Ok((mut animator, mut transitions)) = animator_query.get_mut(*e_animator) else {
        return;
    };

    let tween = Tween::new(
        EaseFunction::QuadraticOut,
        Duration::from_millis(HAND_TRAVEL_TIME_MS),
        TransformPositionLens {
            start: hand_tf.translation,
            end: impact_position + Vec3::Y * 8.0,
        },
    )
    .then(Delay::new(Duration::from_millis(HAND_IMPACT_PAUSE_MS)))
    .then(Tween::new(
        EaseFunction::CubicOut,
        Duration::from_millis(HAND_IMPACT_TIME_MS),
        TransformPositionLens {
            start: impact_position + Vec3::Y * 8.0,
            end: impact_position,
        },
    ));

    transitions
        .play(animator.as_mut(), graph.fist, Duration::from_millis(50))
        .set_speed(graph.fist_speed);

    let idle_animation = graph.idle.last().copied();
    let e_animator = *e_animator;
    let hand = hand.clone();
    commands.entity(e_hand).insert(HandInMotion);
    commands
        .spawn((
            TweenAnim::new(tween),
            AnimTarget::component::<Transform>(e_hand),
            TurnHanger,
        ))
        .observe(
            move |_trigger: On<AnimCompletedEvent>,
                  mut commands: Commands,
                  mut animator_query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>| {
                if let Some(idle_animation) = idle_animation
                    && let Ok((mut animator, mut transitions)) =
                        animator_query.get_mut(e_animator)
                {
                    transitions
                        .play(&mut animator, idle_animation, Duration::from_millis(50))
                        .set_repeat(RepeatAnimation::Forever);
                }

                commands.trigger(MeleeImpact {
                    entity: e_action,
                    target: e_enemy,
                });

                let tween = Tween::new(
                    EaseFunction::QuadraticOut,
                    Duration::from_millis(HAND_RETURN_TIME_MS),
                    TransformPositionLens {
                        start: impact_position,
                        end: hand.rest_position.translation,
                    },
                );

                commands
                    .spawn((
                        TweenAnim::new(tween),
                        AnimTarget::component::<Transform>(e_hand),
                        TurnHanger,
                    ))
                    .observe(move |_trigger: On<AnimCompletedEvent>, mut commands: Commands| {
                        commands.entity(e_hand).remove::<HandInMotion>();
                    })
                    .observe(crate::systems::despawn_tween_entity);
            },
        )
        .observe(crate::systems::despawn_tween_entity);
}

impl ActionBehavior for Crush {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<MeleeImpact>,
             crush_query: Query<(), With<Crush>>,
             action_query: Query<&OwnedByUnit>,
             mut damage_events: MessageWriter<DamageEvent>| {
                if crush_query.get(trigger.entity).is_err() {
                    return;
                }
                let Ok(OwnedByUnit(e_unit)) = action_query.get(trigger.entity) else {
                    return;
                };

                damage_events.write(DamageEvent {
                    damage: Damage {
                        ty: DamageVariant::Bash,
                        value: 2.0,
                        source: Some(*e_unit),
                    },
                    target: trigger.target,
                });
            },
        )
    }
}

#[derive(Component)]
#[require(
    Action { name: "Slap", description: "Damage 2 front, move to adjacent tile" },
    ActionType = ActionType::Melee,
    Damage,
    FrontTarget,
    SingleTarget,
    LineOfSight,
    MultiHit,
    HasSecondaryTarget,
)]
pub struct Slap;

impl ActionBehavior for Slap {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<MeleeImpact>,
             action_query: Query<&OwnedByUnit>,
             target_cells: Query<&OccupyingCell>,
             secondary_target_query: Single<Entity, With<SecondaryTarget>>,
             coord_query: Query<&HexCoord>,
             mut damage_events: MessageWriter<DamageEvent>,
             mut move_events: MessageWriter<MovementEvent>| {
                let Ok(OwnedByUnit(e_unit)) = action_query.get(trigger.entity) else {
                    return;
                };
                let Ok(OccupyingCell(e_enemy_cell)) = target_cells.get(trigger.target) else {
                    return;
                };
                let e_knock_cell = secondary_target_query.into_inner();

                let Ok(attack_src) = coord_query.get(*e_enemy_cell) else {
                    return;
                };
                let attack_dst = coord_query.get(e_knock_cell).unwrap();

                damage_events.write(DamageEvent {
                    damage: Damage {
                        ty: DamageVariant::Bash,
                        value: 2.0,
                        source: Some(*e_unit),
                    },
                    target: trigger.target,
                });

                move_events.write(MovementEvent {
                    direction: HexCoord::new(
                        attack_dst.q - attack_src.q,
                        attack_dst.r - attack_src.r,
                    ),
                    target: trigger.target,
                });
            },
        )
    }
}

#[derive(Component)]
#[require(
    Action { name: "Gaze", description: "Mark 1" },
    ActionType = ActionType::Cast,
    Debuff,
    FrontTarget,
    SingleTarget,
    LineOfSight,
)]
pub struct Gaze;

impl ActionBehavior for Gaze {
    fn play() -> Observer {
        Observer::new(
            |_trigger: On<Played>,
             mut commands: Commands,
             target_query: Single<&OccupiedByUnit, With<Target>>| {
                let occupied_by = target_query.into_inner();
                let e_target = occupied_by.iter().next().unwrap();
                commands
                    .entity(e_target)
                    .entry::<Stacks<Mark>>()
                    .or_default()
                    .and_modify(|mut stacks| stacks.add(1));
            },
        )
    }
}

#[derive(Component)]
#[require(
    Action {
        name: "Swallow",
        description: "ABY 3 to enemies in an area",
    },
    ActionType = ActionType::Cast,
    Damage,
    LineOfSight,
    CellTarget,
    PatternTarget(Vec::from(HexCoord::SEVEN)),
)]
pub struct Swallow;

impl ActionBehavior for Swallow {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             action_query: Query<&OwnedByUnit>,
             target_query: Query<&OccupiedByUnit, With<Target>>,
             mut damage_events: MessageWriter<DamageEvent>| {
                dbg!(target_query.iter().len());
                for occupied_by in target_query {
                    let e_target = occupied_by.iter().next().unwrap();
                    let Ok(OwnedByUnit(e_unit)) = action_query.get(trigger.entity) else {
                        return;
                    };

                    damage_events.write(DamageEvent {
                        damage: Damage {
                            ty: DamageVariant::Abyssal,
                            value: 3.0,
                            source: Some(*e_unit),
                        },
                        target: e_target,
                    });
                }
            },
        )
    }
}

#[derive(Resource)]
pub struct NineSmokeEffect(pub Handle<EffectAsset>);

impl FromWorld for NineSmokeEffect {
    fn from_world(world: &mut World) -> Self {
        let mut effects = world.resource_mut::<Assets<EffectAsset>>();

        let writer = ExprWriter::new();

        let angle = writer.rand(ScalarType::Float) * writer.lit(TAU);

        let max_radius = writer.lit(0.4);
        let r = writer.rand(ScalarType::Float).sqrt() * max_radius.clone();

        let x = r.clone() * angle.clone().cos();
        let y = writer.lit(-0.4);
        let z = r.clone() * angle.sin();
        let position = x.vec3(y, z).expr();

        let initial_angle = r * writer.lit((PI / 36.0) / 0.4);
        let velocity_x = initial_angle.clone().sin();
        let velocity_y = initial_angle.cos() * writer.lit(-1.0);
        let velocity = velocity_x.vec3(velocity_y, writer.lit(0.0)).expr();

        let init_pos = SetAttributeModifier::new(Attribute::POSITION, position);
        let init_velocity = SetAttributeModifier::new(Attribute::VELOCITY, velocity);
        let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
        let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, writer.lit(3.0).expr());
        let init_color = SetAttributeModifier::new(
            Attribute::COLOR,
            writer.lit(LinearRgba::BLACK.as_u32()).expr(),
        );
        let init_size = SetAttributeModifier::new(Attribute::SIZE, writer.lit(0.8).expr());
        // let drag = AccelModifier::new(writer.lit(Vec3::new(0.0, 0.0, 0.1)).expr());

        let texture_slot = writer.lit(0u32).expr();
        let mut module = writer.finish();
        module.add_texture_slot("smoke");

        let mut color_gradient = bevy_hanabi::Gradient::new();
        color_gradient.add_key(0.0, Vec4::new(0.0, 0.0, 0.0, 1.0));
        color_gradient.add_key(1.0, Vec4::ZERO);

        let h_effect = effects.add(
            EffectAsset::new(4096, SpawnerSettings::rate(100.0.into()), module)
                .with_name("NineSmoke")
                .init(init_pos)
                .init(init_velocity)
                .init(init_age)
                .init(init_lifetime)
                .init(init_color)
                .init(init_size)
                .with_simulation_space(SimulationSpace::Local)
                .add_render_modifier(Box::new(ParticleTextureModifier::new(texture_slot)))
                .add_render_modifier(Box::new(ColorOverLifetimeModifier::new(color_gradient))), // .update(drag),
        );

        Self(h_effect)
    }
}

#[derive(Resource)]
pub struct NineKillEffect(pub Handle<EffectAsset>);

impl FromWorld for NineKillEffect {
    fn from_world(world: &mut World) -> Self {
        let mut effects = world.resource_mut::<Assets<EffectAsset>>();

        let writer = ExprWriter::new();

        let angle = writer.rand(ScalarType::Float) * writer.lit(TAU);

        let pi_div_3 = writer.lit(FRAC_PI_3);
        let pi_div_6 = writer.lit(FRAC_PI_6);

        let local_angle = (angle.clone() % pi_div_3) - pi_div_6;
        let edge_profile = local_angle.cos();

        let max_radius = writer.lit(0.5);
        let r = writer.rand(ScalarType::Float).sqrt() * (max_radius / edge_profile);

        let x = r.clone() * angle.clone().cos();
        let y = r * angle.sin();
        let z = writer.lit(-0.1);
        let position = x.vec3(y, z).expr();

        let init_pos = SetAttributeModifier::new(Attribute::POSITION, position);
        let init_velocity = SetAttributeModifier::new(
            Attribute::VELOCITY,
            writer.lit(Vec3::new(0.0, 0.0, -1.0)).expr(),
        );
        let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
        let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, writer.lit(1.0).expr());
        let init_color = SetAttributeModifier::new(
            Attribute::COLOR,
            writer.lit(LinearRgba::BLACK.as_u32()).expr(),
        );
        let init_size = SetAttributeModifier::new(Attribute::SIZE, writer.lit(0.1).expr());
        let gravity = AccelModifier::new(writer.lit(Vec3::new(0.0, 0.0, 0.1)).expr());

        let h_effect = effects.add(
            EffectAsset::new(4096, SpawnerSettings::rate(100.0.into()), writer.finish())
                .with_name("HexagonSpawner")
                .init(init_pos)
                .init(init_velocity)
                .init(init_age)
                .init(init_lifetime)
                .init(init_color)
                .init(init_size)
                .with_simulation_space(SimulationSpace::Local)
                .update(gravity),
        );

        Self(h_effect)
    }
}

pub fn kill_effect(
    trigger: On<KillingSomething>,
    mut commands: Commands,
    kill_effect: Res<NineKillEffect>,
) {
    info!("activating kill effect");
    let e_effect = commands
        .spawn(ParticleEffect::new(kill_effect.0.clone()))
        .id();
    commands.entity(trigger.killed).add_child(e_effect);

    commands.entity(trigger.killed).observe(
        move |trigger: On<Killed>, mut commands: Commands, unit_query: Query<&Transform>| {
            info!("killing");
            let unit_tf = unit_query.get(trigger.entity).unwrap();
            let tween = Tween::new(
                EaseFunction::QuinticIn,
                Duration::from_millis(1000),
                TransformPositionLens {
                    start: unit_tf.translation,
                    end: unit_tf.translation - Vec3::new(0.0, 8.0, 0.0),
                },
            );
            commands
                .entity(trigger.entity)
                .insert(TweenAnim::new(tween))
                .observe(
                    move |_trigger: On<AnimCompletedEvent>, mut commands: Commands| {
                        info!("killed");
                        commands.entity(e_effect).despawn();
                    },
                );
        },
    );
}
