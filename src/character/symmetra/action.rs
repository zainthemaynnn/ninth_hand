use std::time::Duration;

use bevy::{ecs::relationship::Relationship, platform::collections::HashMap, prelude::*};
use bevy_tweening::{Tween, TweenAnim};

use crate::{
    actions::{
        action::{Action, ActionBehavior, ActionType, OwnedByUnit, Played},
        tags::{self, *},
        target::Target,
    },
    asset::MaterialBaseColorLens,
    character::symmetra::glyph::GlyphCost,
    damage::{DamageEvent, DamageVariant},
    field::OccupiedByUnit,
    unit::UnitColor,
};

use super::{
    glyph::{Glyph, GlyphColor},
    model::Chroma,
};
#[derive(Component)]
#[require(
	Action { name: "Red Glyph", description: "Place red glyph (HOT 1)" },
	ActionType = ActionType::Cast,
	CellTarget,
	CellEffect,
	tags::Glyph,
)]
pub struct SummonRedGlyph;

impl ActionBehavior for SummonRedGlyph {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             commands: Commands,
             target_query: Query<Entity, With<Target>>,
             action_query: Query<&OwnedByUnit>,
             chroma_query: Query<(&UnitColor, &Chroma)>| {
                place_glyphs_on_action(
                    trigger,
                    GlyphColor::Red,
                    commands,
                    target_query,
                    action_query,
                    chroma_query,
                );
            },
        )
    }
}

#[derive(Component)]
#[require(
	Action { name: "Blue Glyph", description: "Place blue glyph (CLD 1)" },
	ActionType = ActionType::Cast,
	CellTarget,
	CellEffect,
	tags::Glyph,
)]
pub struct SummonBlueGlyph;

impl ActionBehavior for SummonBlueGlyph {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             commands: Commands,
             target_query: Query<Entity, With<Target>>,
             action_query: Query<&OwnedByUnit>,
             chroma_query: Query<(&UnitColor, &Chroma)>| {
                place_glyphs_on_action(
                    trigger,
                    GlyphColor::Blue,
                    commands,
                    target_query,
                    action_query,
                    chroma_query,
                );
            },
        )
    }
}

#[derive(Component)]
#[require(
	Action { name: "Green Glyph", description: "Place green glyph (PLG 1)" },
	ActionType = ActionType::Cast,
	CellTarget,
	CellEffect,
	tags::Glyph,
)]
pub struct SummonGreenGlyph;

impl ActionBehavior for SummonGreenGlyph {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             commands: Commands,
             target_query: Query<Entity, With<Target>>,
             action_query: Query<&OwnedByUnit>,
             chroma_query: Query<(&UnitColor, &Chroma)>| {
                place_glyphs_on_action(
                    trigger,
                    GlyphColor::Green,
                    commands,
                    target_query,
                    action_query,
                    chroma_query,
                );
            },
        )
    }
}

pub fn place_glyphs_on_action(
    trigger: On<Played>,
    color: GlyphColor,
    mut commands: Commands,
    target_query: Query<Entity, With<Target>>,
    action_query: Query<&OwnedByUnit>,
    chroma_query: Query<(&UnitColor, &Chroma)>,
) {
    let e_owner = action_query.get(trigger.entity).unwrap().get();
    for e_target in target_query {
        commands.entity(e_target).insert(Glyph {
            owner: e_owner,
            color,
        });

        let (unit_color, chroma) = chroma_query.get(e_owner).unwrap();

        let tween = Tween::new(
            EaseFunction::QuadraticOut,
            Duration::from_millis(100),
            MaterialBaseColorLens {
                start: unit_color.0.to_linear(),
                end: color.damage_variant().color().to_linear(),
            },
        )
        .then(Tween::new(
            EaseFunction::QuadraticIn,
            Duration::from_millis(500),
            MaterialBaseColorLens {
                start: color.damage_variant().color().to_linear(),
                end: unit_color.0.to_linear(),
            },
        ));

        commands.entity(chroma.0).insert(TweenAnim::new(tween));
    }
}

#[derive(Component)]
#[require(
    Action { name: "Square Off", description: "8 HOT to target" },
    ActionType = ActionType::Cast,
    FrontTarget,
    GlyphCost::new(HashMap::from([
        (GlyphColor::Red, 2),
    ])),
)]
pub struct SquareOff;

impl ActionBehavior for SquareOff {
    fn play() -> Observer {
        Observer::new(
            |trigger: On<Played>,
             action_query: Query<&OwnedByUnit>,
             target_query: Query<&OccupiedByUnit, With<Target>>,
             mut damage_events: MessageWriter<DamageEvent>| {
                for occupied_by in target_query {
                    let e_target = occupied_by.iter().next().unwrap();
                    let Ok(OwnedByUnit(e_unit)) = action_query.get(trigger.entity) else {
                        return;
                    };

                    damage_events.write(DamageEvent {
                        damage: crate::damage::Damage {
                            ty: DamageVariant::Heat,
                            value: 8.0,
                            source: Some(*e_unit),
                        },
                        target: e_target,
                    });
                }
            },
        )
    }
}
