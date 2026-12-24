//! Soldiers in its castles. When enemies come close to one, the archers
//! nearby go in and shoot from its walls, where nobody can strike them while
//! it stands. They come out again once the enemies are gone.
use super::*;

/// Enemy soldiers this near a castle, in tiles, send archers into it...
const AT_THE_GATES: f32 = 14.0;
/// ...if there are this many of them, and those inside come out again once
/// none is as near as that.
const WORTH_THE_WALLS: usize = 3;
const GONE: f32 = 20.0;
/// Archers no further from a castle than this get inside in time.
const AT_HAND: f32 = 14.0;

impl<'a> Turn<'a> {
    /// Its castles that take soldiers in, each with how many are inside and
    /// how many it has room for.
    fn castles(&self) -> Vec<(&'a BuildingView, u32, u32)> {
        if lab_banned(self.player, "Garrison") { return Vec::new(); }
        self.own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating)
            .filter_map(|b| {
                let holds = self.def(b.building_type)?.garrison.as_ref()?.capacity;
                let within = |u: &&UnitView| u.inside == Some(b.id);
                let inside = self.view.units.iter().filter(within).count() as u32;
                Some((b, inside, holds.saturating_sub(inside)))
            })
            .collect()
    }

    /// Let everyone out of the castles that none of `threats` is near.
    pub(super) fn open_its_castles(&mut self, threats: &[&UnitView]) {
        for (castle, inside, _) in self.castles() {
            let near = |t: &&UnitView| castle_reach(castle, t) <= GONE;
            if inside > 0 && !threats.iter().any(near) {
                self.commands.push(GameCommand::Ungarrison {
                    building: castle.id,
                });
            }
        }
    }

    /// Send the archers of `guard` who are at hand into the castles that
    /// `threats` are coming for. They leave the guard: nobody else has
    /// orders for them.
    pub(super) fn man_its_castles(&mut self, guard: &mut Vec<&UnitView>, threats: &[&UnitView]) {
        for (castle, _, mut room) in self.castles() {
            let near = |t: &&&UnitView| castle_reach(castle, t) <= AT_THE_GATES;
            if threats.iter().filter(near).count() < WORTH_THE_WALLS {
                continue;
            }
            let mut goes = Vec::new();
            guard.sort_by(|a, b| {
                let far = |u: &UnitView| castle_reach(castle, u);
                far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id))
            });
            guard.retain(|u| {
                let at_hand = u.unit_type == UnitType::Archer && castle_reach(castle, u) <= AT_HAND;
                if !at_hand || room == 0 {
                    return true;
                }
                room -= 1;
                // On the way already, unless something called them off.
                if !u.moving || self.turn_comes(u) {
                    goes.push(u.id);
                }
                false
            });
            guard.sort_by_key(|u| u.id);
            if !goes.is_empty() {
                self.commands.push(GameCommand::Garrison {
                    entities: goes,
                    building: castle.id,
                });
            }
        }
    }
}

/// How far `unit` is from the middle of `castle`, in tiles.
fn castle_reach(castle: &BuildingView, unit: &UnitView) -> f32 {
    shared::distance(castle.x, castle.z, unit.x, unit.z)
}
