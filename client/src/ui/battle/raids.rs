//! Word of an air raid on its way: which of the player's things it is after,
//! while there is still time to man the guns.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::Vec2;
use shared::{
    AirPhase, EntityId, EntitySnapshot, EntityType, PlayerId, WorldSnapshot, RAID_WARNING,
};

/// The least time between two warnings, in seconds.
const WARN_EVERY: f32 = 5.0;

/// What of `me`'s enemy squadrons are on their way to bomb, and within
/// [`RAID_WARNING`] of.
fn sought(snapshot: &WorldSnapshot, me: PlayerId) -> BTreeMap<EntityId, &EntitySnapshot> {
    let raiders = snapshot.entities.iter().filter(|e| e.owner != Some(me));
    raiders
        .filter_map(|e| {
            let air = e.air.filter(|air| air.phase == AirPhase::Raiding)?;
            let target = air.target?;
            let at = snapshot
                .entities
                .binary_search_by_key(&target, |e| e.id)
                .ok()?;
            let target = &snapshot.entities[at];
            let away = grid(e).distance(grid(target));
            (target.owner == Some(me) && away <= RAID_WARNING).then_some((target.id, target))
        })
        .collect()
}

fn grid(entity: &EntitySnapshot) -> Vec2 {
    Vec2::new(entity.position[0], entity.position[2])
}

/// The raids the player has been told of.
#[derive(Default)]
pub(super) struct RaidWatch {
    /// What they are after, for as long as anyone is on the way to it: a
    /// raid's squadrons come in one behind the other.
    told: BTreeSet<EntityId>,
    /// Seconds until another warning may be given.
    quiet: f32,
}

impl RaidWatch {
    pub(super) fn tick(&mut self, dt: f32) {
        self.quiet = (self.quiet - dt).max(0.0);
    }

    /// Look at a new snapshot. What to tell the player of raids they haven't
    /// been told of yet, if any, and where all those on their way are
    /// heading. Things are named by `name`.
    pub(super) fn look(
        &mut self,
        snapshot: &WorldSnapshot,
        me: PlayerId,
        name: impl Fn(EntityType) -> Option<String>,
    ) -> Option<(String, Vec<Vec2>)> {
        let sought = sought(snapshot, me);
        self.told.retain(|id| sought.contains_key(id));
        let new: Vec<EntityType> = sought
            .iter()
            .filter(|(id, _)| !self.told.contains(id))
            .map(|(_, target)| target.entity_type)
            .collect();
        // One that has to wait its turn is told of then.
        if new.is_empty() || self.quiet > 0.0 {
            return None;
        }
        self.quiet = WARN_EVERY;
        self.told = sought.keys().copied().collect();
        let what = match new[..] {
            // A wonder has a name of its own: "your Eiffel Tower".
            [one @ EntityType::Building(kind)] if kind.is_wonder() => {
                name(one).map(|name| format!("your {name}"))
            }
            [one] => name(one).map(|name| format!("your {}", name.to_lowercase())),
            _ => None,
        }
        .unwrap_or_else(|| "several places at once".to_owned());
        Some((
            format!("Enemy aircraft are coming for {what}!"),
            sought.into_values().map(grid).collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_piece;
    use crate::input::sorties::tests::squadron;
    use shared::BuildingType;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    /// Two squadrons of the rival's, this far from the wells of `me` they
    /// are after.
    fn world(away: f32) -> WorldSnapshot {
        let mut world = WorldSnapshot::new(1);
        let well = EntityType::Building(BuildingType::OilWell);
        world.entities = vec![
            scene_piece(EntityId(1), ME, well, 0., 0.),
            scene_piece(EntityId(2), ME, well, 0., 30.),
        ];
        for (id, target) in [(3, 1), (4, 2)] {
            let mut raider = squadron(id, 9, AirPhase::Raiding);
            raider.owner = Some(RIVAL);
            raider.position = [away, 0., 0.];
            raider.air.as_mut().unwrap().target = Some(EntityId(target));
            world.entities.push(raider);
        }
        world
    }

    fn look(watch: &mut RaidWatch, world: &WorldSnapshot, me: PlayerId) -> Option<(String, usize)> {
        let name = |_| Some("Oil Well".to_owned());
        watch
            .look(world, me, name)
            .map(|(text, places)| (text, places.len()))
    }

    #[test]
    fn a_raid_is_told_of_once_it_is_near_and_only_to_whom_it_is_after() {
        let mut watch = RaidWatch::default();
        assert_eq!(look(&mut watch, &world(61.), ME), None);
        assert_eq!(look(&mut watch, &world(20.), RIVAL), None);
        // Flying home, or with nothing found to bomb.
        let mut harmless = world(20.);
        harmless.entities[2].air.as_mut().unwrap().phase = AirPhase::Returning;
        harmless.entities[3].air.as_mut().unwrap().target = None;
        assert_eq!(look(&mut watch, &harmless, ME), None);

        let mut one = world(50.);
        one.entities.pop();
        let well = "Enemy aircraft are coming for your oil well!".to_owned();
        assert_eq!(look(&mut watch, &one, ME), Some((well.clone(), 1)));
        // Once, though it comes nearer, with another squadron close behind.
        one.entities[2].position[0] = 30.;
        let mut behind = one.entities[2].clone();
        behind.id = EntityId(4);
        behind.position[0] = 40.;
        one.entities.push(behind);
        watch.tick(WARN_EVERY);
        assert_eq!(look(&mut watch, &one, ME), None);

        // It is news again once they have been and gone.
        assert_eq!(look(&mut watch, &harmless, ME), None);
        assert_eq!(look(&mut watch, &one, ME), Some((well, 1)));
    }

    #[test]
    fn a_wonder_going_up_is_called_by_its_name() {
        let mut world = world(50.);
        world.entities.pop();
        world.entities[0].entity_type = EntityType::Building(BuildingType::EiffelTower);
        let name = |_| Some("Eiffel Tower".to_owned());
        let told = RaidWatch::default().look(&world, ME, name);
        let (words, _) = told.expect("a warning");
        assert_eq!(words, "Enemy aircraft are coming for your Eiffel Tower!");
    }

    #[test]
    fn a_second_raid_elsewhere_is_told_of_as_well_in_its_turn() {
        let mut watch = RaidWatch::default();
        let mut one = world(50.);
        one.entities.pop();
        assert!(look(&mut watch, &one, ME).is_some());
        // Too soon after the first, but not forgotten.
        assert_eq!(look(&mut watch, &world(45.), ME), None);
        watch.tick(WARN_EVERY);
        let (words, places) = look(&mut watch, &world(20.), ME).expect("the second");
        assert!(words.ends_with("your oil well!"), "{words}");
        assert_eq!(places, 2, "both are shown");

        // Two at once share a warning.
        let (words, places) = look(&mut RaidWatch::default(), &world(40.), ME).expect("both");
        assert!(words.contains("several places"), "{words}");
        assert_eq!(places, 2);
    }
}
