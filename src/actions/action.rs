use bevy::prelude::*;
use bevy_asset_loader::prelude::*;

use crate::{
    asset::GameState,
    turn::{Cpu, Player, TurnState, set_ally_rival},
};

use super::{card, draw, target};

pub struct ActionPlugin;

impl Plugin for ActionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<draw::DrawEvent>()
            .add_observer(card::add_default_card_art)
            .add_systems(OnEnter(GameState::InGame), card::set_action_bar)
            .add_systems(
                Update,
                (
                    card::add_generic_card_art,
                    card::estimate_text_color,
                    card::update_action_bar_widths,
                    card::update_action_card_overlap,
                )
                    .chain()
                    .before(card::update_action_bar)
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(
                OnEnter(TurnState::EnemySelect),
                (
                    target::update_front_can_target,
                    target::update_cell_can_target,
                    target::update_glyph_can_target,
                    target::update_secondary_can_target,
                )
                    .chain()
                    .after(set_ally_rival::<Cpu, Player>),
            )
            .add_systems(
                Update,
                (
                    target::update_front_can_target,
                    target::update_cell_can_target,
                    target::update_glyph_can_target,
                    target::update_secondary_can_target,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    card::update_action_bar,
                    card::select_deselect_card,
                    card::deselect_action_on_card_deselect.after(card::select_deselect_card),
                    card::select_action_on_card_select
                        .after(card::deselect_action_on_card_deselect)
                        .after(target::update_secondary_can_target),
                    discard_deactivated_actions,
                )
                    .run_if(
                        in_state(TurnState::Player)
                            .or_else(in_state(TurnState::PlayerStart))
                            .or_else(in_state(TurnState::PlayerDone)),
                    ),
            )
            .add_observer(card::select_card_animation)
            .add_observer(card::deselect_card_animation)
            .add_observer(target::deselect_action_cells_on_deselect)
            .add_observer(target::active_unit_target)
            .add_observer(target::front_target)
            .add_observer(target::cell_target)
            .add_observer(target::glyph_target)
            .add_observer(target::preview_pattern_on_hover)
            .add_observer(target::restore_targetable_highlights_on_unhover)
            .add_observer(target::add_target_on_click)
            .add_observer(target::add_secondary_target_on_click)
            .add_observer(target::play_primary_target_action)
            .add_observer(target::play_pattern_target_action)
            .add_observer(target::play_secondary_target_action)
            .add_observer(trigger_action_animation)
            .add_observer(deselect_played_action)
            .add_observer(card::discard_card_animation)
            .configure_loading_state(
                LoadingStateConfig::new(GameState::AssetLoading)
                    .load_collection::<card::CardAssets>(),
            );
    }
}

#[derive(Component, Default)]
pub struct Action {
    pub name: &'static str,
    pub description: &'static str,
}

pub trait ActionBehavior {
    fn play() -> Observer;
}

pub trait SpawnAction {
    fn spawn_action<T: ActionBehavior + Component>(&mut self, owner: Entity, action: T) -> Entity;
}

impl SpawnAction for Commands<'_, '_> {
    fn spawn_action<T: ActionBehavior + Component>(&mut self, owner: Entity, action: T) -> Entity {
        self.spawn((action, OwnedByUnit(owner)))
            .with_children(|parent| {
                parent.spawn(T::play().with_entity(parent.target_entity()));
            })
            .id()
    }
}

/// The `Unit` owning this action.
#[derive(Component, Debug)]
#[relationship(relationship_target = OwnsAction)]
pub struct OwnedByUnit(pub Entity);

/// The `Action`s owned by this unit.
#[derive(Component, Debug)]
#[relationship_target(relationship = OwnedByUnit)]
pub struct OwnsAction(Vec<Entity>);

#[derive(Component)]
pub struct AvailableAction;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct SelectedAction;

#[derive(Component)]
pub struct QueuedAction;

#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct InPlay;

#[derive(Component, Debug, Default)]
pub enum ActionType {
    #[default]
    Melee,
    Cast,
}

#[derive(EntityEvent)]
pub struct Played {
    pub entity: Entity,
}

#[derive(EntityEvent)]
pub struct Melee {
    pub entity: Entity,
    pub action: Entity,
}

#[derive(EntityEvent)]
pub struct MeleeImpact {
    pub entity: Entity,
    pub target: Entity,
}

#[derive(EntityEvent)]
pub struct Cast {
    pub entity: Entity,
}

pub fn trigger_action_animation(
    trigger: On<Played>,
    mut commands: Commands,
    action_query: Query<(&OwnedByUnit, &ActionType)>,
) {
    let Ok((OwnedByUnit(unit), action_type)) = action_query.get(trigger.entity) else {
        return;
    };

    match action_type {
        ActionType::Melee => commands.trigger(Melee {
            entity: *unit,
            action: trigger.entity,
        }),
        ActionType::Cast => commands.trigger(Cast { entity: *unit }),
    }
}

pub fn deselect_played_action(
    trigger: On<Played>,
    mut commands: Commands,
    action_query: Query<&super::card::OwnsCard>,
) {
    commands
        .entity(trigger.entity)
        .remove::<(SelectedAction, AvailableAction)>();
    if let Ok(owns_card) = action_query.get(trigger.entity) {
        commands
            .entity(owns_card.entity())
            .insert(super::card::Discarded);
    }
}
pub fn discard_deactivated_actions(
    mut commands: Commands,
    mut discarded: RemovedComponents<AvailableAction>,
    action_query: Query<&super::card::OwnsCard>,
) {
    for e_action in discarded.read() {
        if let Ok(owns_card) = action_query.get(e_action) {
            commands
                .entity(owns_card.entity())
                .insert(super::card::Discarded);
        }
    }
}
