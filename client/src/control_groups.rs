//! Control groups. Ctrl and a number key (⌘ and the number on a Mac too)
//! keeps what is selected of the player's own as that number's group; the
//! number selects the group again, and pressed twice quickly also brings the
//! camera to it. Shift and the number adds the group to the selection; Ctrl,
//! Shift and the number adds the selection to the group.
//!
//! Groups are the client's alone: never sent, never in the sim, and
//! forgotten when the match ends. What is gone (or no longer the player's)
//! drops out of its groups; those inside a building or aboard a ship stay in
//! theirs but are only selected once they are out. The bar shows a tab for
//! each group (`ui::group_tabs`).

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::EguiContexts;
use shared::{EntityId, EntitySnapshot, EntityType, PlayerId, WorldSnapshot};

use crate::camera::MainCamera;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::session::SimSession;

pub struct ControlGroupsPlugin;

impl Plugin for ControlGroupsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ControlGroups>()
            .add_systems(Update, group_keys.run_if(in_state(GameState::InGame)))
            // A new match starts from one of these, with no groups.
            .add_systems(OnEnter(GameState::MainMenu), forget_groups)
            .add_systems(OnEnter(GameState::PlayMenu), forget_groups)
            .add_systems(OnEnter(GameState::Multiplayer), forget_groups)
            .add_systems(OnEnter(GameState::GameSetup), forget_groups);
    }
}

/// How many groups there are: one for each number key, 0 to 9.
pub const SLOTS: usize = 10;

/// The groups in the order of the number keys along the keyboard: 1 to 9,
/// then 0.
pub const KEY_ORDER: [usize; SLOTS] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 0];

/// A second press of a group's key (or click on its tab) this soon after
/// the first brings the camera to the group, in seconds.
pub const DOUBLE_TAP_SECONDS: f64 = 0.4;

/// The number keys, along the top row and on the keypad, and the group each
/// one is. Key codes are where a key is, not what it types, so on a layout
/// whose digits need Shift (AZERTY) the same keys still work.
const KEYS: [(KeyCode, usize); 2 * SLOTS] = [
    (KeyCode::Digit0, 0),
    (KeyCode::Digit1, 1),
    (KeyCode::Digit2, 2),
    (KeyCode::Digit3, 3),
    (KeyCode::Digit4, 4),
    (KeyCode::Digit5, 5),
    (KeyCode::Digit6, 6),
    (KeyCode::Digit7, 7),
    (KeyCode::Digit8, 8),
    (KeyCode::Digit9, 9),
    (KeyCode::Numpad0, 0),
    (KeyCode::Numpad1, 1),
    (KeyCode::Numpad2, 2),
    (KeyCode::Numpad3, 3),
    (KeyCode::Numpad4, 4),
    (KeyCode::Numpad5, 5),
    (KeyCode::Numpad6, 6),
    (KeyCode::Numpad7, 7),
    (KeyCode::Numpad8, 8),
    (KeyCode::Numpad9, 9),
];

/// The keys that make a number key set a group: Ctrl, and ⌘ (or the
/// Windows key), which a Mac player reaches for.
const SET_KEYS: [KeyCode; 4] = [
    KeyCode::ControlLeft,
    KeyCode::ControlRight,
    KeyCode::SuperLeft,
    KeyCode::SuperRight,
];

const SHIFT_KEYS: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];

/// The player's control groups, by number.
#[derive(Resource, Default)]
pub struct ControlGroups {
    groups: [Vec<EntityId>; SLOTS],
    /// The group last called up and when (seconds since startup), to tell a
    /// double tap.
    last_tap: Option<(usize, f64)>,
}

impl ControlGroups {
    /// Every group, by number: what a save keeps.
    pub fn all(&self) -> &[Vec<EntityId>] {
        &self.groups
    }

    /// The groups a save kept (the gone drop out the first time one is
    /// called up, as ever).
    pub fn resume(&mut self, groups: &[Vec<EntityId>]) {
        *self = Self::default();
        for (slot, ids) in groups.iter().take(SLOTS).enumerate() {
            self.groups[slot] = ids.clone();
        }
    }

    /// Make group `slot` exactly `ids` (none empties it).
    pub fn set(&mut self, slot: usize, ids: Vec<EntityId>) {
        self.groups[slot] = ids;
    }

    /// Add to group `slot` those of `ids` not in it yet.
    pub fn extend(&mut self, slot: usize, ids: &[EntityId]) {
        let group = &mut self.groups[slot];
        for &id in ids {
            if !group.contains(&id) {
                group.push(id);
            }
        }
    }

    /// Group `slot`'s members that can be selected now: `player`'s, still
    /// there, and not inside anything.
    pub fn members(
        &self,
        slot: usize,
        snapshot: &WorldSnapshot,
        player: PlayerId,
    ) -> Vec<EntityId> {
        self.groups[slot]
            .iter()
            .copied()
            .filter(|&id| {
                find(snapshot, id).is_some_and(|e| e.inside.is_none() && keeps(e, player))
            })
            .collect()
    }

    /// Forget group `slot`'s members that are gone or no longer `player`'s
    /// (a captured building), keeping those inside something for later.
    pub fn prune(&mut self, slot: usize, snapshot: &WorldSnapshot, player: PlayerId) {
        self.groups[slot].retain(|&id| find(snapshot, id).is_some_and(|e| keeps(e, player)));
    }

    /// Note a press of group `slot`'s key at `now` (seconds): whether it is
    /// the second of a double tap.
    pub fn tap(&mut self, slot: usize, now: f64) -> bool {
        let double = self
            .last_tap
            .is_some_and(|(last, at)| last == slot && now - at <= DOUBLE_TAP_SECONDS);
        // A third press starts a new pair.
        self.last_tap = (!double).then_some((slot, now));
        double
    }
}

/// `id` in `snapshot`, whose entities are in id order.
fn find(snapshot: &WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    snapshot
        .entities
        .binary_search_by_key(&id, |e| e.id)
        .ok()
        .map(|i| &snapshot.entities[i])
}

/// Whether a group of `player`'s may hold `entity`: a unit or building of
/// theirs.
fn keeps(entity: &EntitySnapshot, player: PlayerId) -> bool {
    entity.owner == Some(player)
        && matches!(
            entity.entity_type,
            EntityType::Unit(_) | EntityType::Building(_)
        )
}

/// Those of `ids` that a group of `player`'s may hold, each once.
pub fn own(snapshot: &WorldSnapshot, player: PlayerId, ids: &[EntityId]) -> Vec<EntityId> {
    let mut out: Vec<EntityId> = Vec::new();
    for &id in ids {
        if !out.contains(&id) && find(snapshot, id).is_some_and(|e| keeps(e, player)) {
            out.push(id);
        }
    }
    out
}

/// Where to bring the camera for `ids` (grid x, z): the one nearest their
/// middle, so it lands on the group rather than between two parts of it.
pub fn middle(snapshot: &WorldSnapshot, ids: &[EntityId]) -> Option<Vec2> {
    let at: Vec<(EntityId, Vec2)> = ids
        .iter()
        .filter_map(|&id| find(snapshot, id).map(|e| (id, Vec2::new(e.position[0], e.position[2]))))
        .collect();
    if at.is_empty() {
        return None;
    }
    let mean = at.iter().map(|(_, p)| *p).sum::<Vec2>() / at.len() as f32;
    at.iter()
        .min_by(|a, b| {
            a.1.distance_squared(mean)
                .total_cmp(&b.1.distance_squared(mean))
                .then(a.0 .0.cmp(&b.0 .0))
        })
        .map(|(_, p)| *p)
}

/// Call up group `slot` at `now` (seconds): select it, or with `add` add it
/// to what is selected of the player's own; a double tap also brings
/// `camera` to it. An empty group changes nothing.
pub fn call_up(
    groups: &mut ControlGroups,
    slot: usize,
    add: bool,
    now: f64,
    snapshot: &WorldSnapshot,
    selection: &mut SelectionState,
    camera: Option<&mut Transform>,
) {
    let player = selection.active_player;
    groups.prune(slot, snapshot, player);
    let double = groups.tap(slot, now);
    let members = groups.members(slot, snapshot, player);
    if members.is_empty() {
        return;
    }
    let mine = own(snapshot, player, &selection.selected);
    if add && mine.len() == selection.selected.len() {
        for id in &members {
            selection.add(*id);
        }
    } else {
        selection.select(members.clone());
    }
    if double {
        if let (Some(at), Some(camera)) = (middle(snapshot, &members), camera) {
            let world = crate::iso::grid_to_screen(at.x, at.y);
            camera.translation.x = world.x;
            camera.translation.y = world.y;
        }
    }
}

/// The number keys: set, add to, or call up a group.
#[allow(clippy::too_many_arguments)]
fn group_keys(
    time: Res<Time>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    art_loading: Res<crate::render::MatchArtLoading>,
    tips: Res<crate::ui::Tips>,
    mut selection: ResMut<SelectionState>,
    mut groups: ResMut<ControlGroups>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
    // As for the pointer: nothing while a local match waits for its art or
    // its tips, nor while a text field (the console, chat) has the keys.
    if (art_loading.0 || tips.holds()) && !session.remote {
        return;
    }
    if contexts
        .ctx_mut()
        .is_ok_and(|ctx| ctx.wants_keyboard_input())
    {
        return;
    }
    let Some(slot) = KEYS
        .iter()
        .find(|(key, _)| keyboard.just_pressed(*key))
        .map(|&(_, slot)| slot)
    else {
        return;
    };
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let set = keyboard.any_pressed(SET_KEYS);
    let shift = keyboard.any_pressed(SHIFT_KEYS);
    let player = selection.active_player;
    if set {
        let mine = own(snapshot, player, &selection.selected);
        if shift {
            groups.extend(slot, &mine);
        } else {
            groups.set(slot, mine);
        }
        return;
    }
    let mut camera = camera.single_mut().ok();
    call_up(
        &mut groups,
        slot,
        shift,
        time.elapsed_secs_f64(),
        snapshot,
        &mut selection,
        camera.as_deref_mut(),
    );
}

fn forget_groups(mut groups: ResMut<ControlGroups>) {
    *groups = ControlGroups::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{BuildingType, UnitType};

    fn entity(id: u64, kind: EntityType, owner: u8, x: f32, z: f32) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId::new(id),
            entity_type: kind,
            position: [x, 0.0, z],
            owner: Some(PlayerId(owner)),
            health: None,
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
        }
    }

    fn world(entities: Vec<EntitySnapshot>) -> WorldSnapshot {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = entities;
        snapshot.entities.sort_by_key(|e| e.id);
        snapshot
    }

    const ME: PlayerId = PlayerId(1);
    const SOLDIER: EntityType = EntityType::Unit(UnitType::Infantry);
    const BARRACKS: EntityType = EntityType::Building(BuildingType::Barracks);

    fn ids(list: &[u64]) -> Vec<EntityId> {
        list.iter().map(|&id| EntityId::new(id)).collect()
    }

    fn selection(selected: &[u64]) -> SelectionState {
        let mut selection = SelectionState::default();
        selection.select(ids(selected));
        selection
    }

    #[test]
    fn a_group_keeps_only_the_players_own_units_and_buildings() {
        let snapshot = world(vec![
            entity(1, SOLDIER, 1, 0.0, 0.0),
            entity(2, BARRACKS, 1, 4.0, 4.0),
            entity(3, SOLDIER, 2, 1.0, 1.0),
            entity(
                4,
                EntityType::ResourceNode(shared::ResourceType::Wood),
                0,
                2.0,
                2.0,
            ),
        ]);
        // A rival's soldier, a tree, one that is gone, and a repeat are left out.
        assert_eq!(own(&snapshot, ME, &ids(&[1, 3, 2, 4, 9, 1])), ids(&[1, 2]));
    }

    #[test]
    fn calling_up_a_group_selects_what_is_left_of_it() {
        let mut snapshot = world(vec![
            entity(1, SOLDIER, 1, 0.0, 0.0),
            entity(2, SOLDIER, 1, 2.0, 0.0),
            entity(3, SOLDIER, 1, 4.0, 0.0),
            entity(5, SOLDIER, 1, 9.0, 9.0),
        ]);
        let mut groups = ControlGroups::default();
        groups.set(1, ids(&[1, 2, 3]));
        let mut picked = selection(&[5]);
        call_up(&mut groups, 1, false, 0.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[1, 2, 3]));

        // One died, one went into a castle: the dead one is forgotten, the
        // one inside stays in the group but isn't selected until it is out.
        snapshot.entities.retain(|e| e.id != EntityId::new(2));
        let third = snapshot
            .entities
            .iter()
            .position(|e| e.id == EntityId::new(3))
            .unwrap();
        snapshot.entities[third].inside = Some(EntityId::new(40));
        let mut picked = selection(&[5]);
        call_up(&mut groups, 1, false, 10.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[1]));
        snapshot.entities[third].inside = None;
        call_up(&mut groups, 1, false, 20.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[1, 3]));

        // An empty group leaves the selection as it is.
        let mut picked = selection(&[5]);
        call_up(&mut groups, 4, false, 30.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[5]));
    }

    #[test]
    fn shift_adds_a_group_to_the_selection() {
        let snapshot = world(vec![
            entity(1, SOLDIER, 1, 0.0, 0.0),
            entity(2, SOLDIER, 1, 2.0, 0.0),
            entity(7, SOLDIER, 2, 5.0, 5.0),
        ]);
        let mut groups = ControlGroups::default();
        groups.set(3, ids(&[2]));
        let mut picked = selection(&[1]);
        call_up(&mut groups, 3, true, 0.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[1, 2]));
        // Looking at a rival's unit, there is nothing to add to: the group
        // is selected instead.
        let mut picked = selection(&[7]);
        call_up(&mut groups, 3, true, 5.0, &snapshot, &mut picked, None);
        assert_eq!(picked.selected, ids(&[2]));
    }

    #[test]
    fn a_double_tap_brings_the_camera_to_the_group() {
        let snapshot = world(vec![
            entity(1, SOLDIER, 1, 10.0, 10.0),
            entity(2, SOLDIER, 1, 12.0, 10.0),
            entity(3, SOLDIER, 1, 40.0, 40.0),
        ]);
        let mut groups = ControlGroups::default();
        groups.set(2, ids(&[1, 2, 3]));
        let mut picked = selection(&[]);
        let mut camera = Transform::default();
        call_up(
            &mut groups,
            2,
            false,
            1.0,
            &snapshot,
            &mut picked,
            Some(&mut camera),
        );
        assert_eq!(camera.translation, Vec3::ZERO, "one tap only selects");
        call_up(
            &mut groups,
            2,
            false,
            1.3,
            &snapshot,
            &mut picked,
            Some(&mut camera),
        );
        // To the one nearest the middle, not the empty ground between.
        let middle = middle(&snapshot, &ids(&[1, 2, 3])).unwrap();
        assert_eq!(middle, Vec2::new(12.0, 10.0));
        let world = crate::iso::grid_to_screen(12.0, 10.0);
        assert_eq!(camera.translation.truncate(), world);
    }

    #[test]
    fn a_double_tap_is_two_presses_of_one_key_close_together() {
        let mut groups = ControlGroups::default();
        assert!(!groups.tap(1, 0.0));
        assert!(groups.tap(1, 0.3));
        // A third press starts again.
        assert!(!groups.tap(1, 0.5));
        // Too slow, or another group's key.
        assert!(!groups.tap(1, 2.0));
        assert!(!groups.tap(2, 2.1));
        assert!(groups.tap(2, 2.2));
    }

    #[test]
    fn ctrl_shift_adds_to_a_group_without_repeats() {
        let mut groups = ControlGroups::default();
        groups.set(5, ids(&[1, 2]));
        groups.extend(5, &ids(&[2, 3]));
        assert_eq!(groups.groups[5], ids(&[1, 2, 3]));
        groups.set(5, Vec::new());
        assert!(groups.groups[5].is_empty());
    }
}
