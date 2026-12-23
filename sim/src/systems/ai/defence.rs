//! How it meets whoever comes onto its land: with as many as that takes. So a
//! few raiders neither keep its whole army at home nor lead all of it after
//! them, and nobody runs into a fight that is lost before it begins.
use super::*;
use crate::data::Modifiers;

type Point = (f32, f32);

/// Intruders this near one another have come together, in tiles.
const TOGETHER: f32 = 10.;
/// A soldier who fights this near a band is fighting that one.
const AT_GRIPS: f32 = 12.;
/// Those it has to send count for this many times those they go for: they win
/// it with nearly two thirds of them left.
const ENOUGH: f32 = 1.3;
/// Who has nothing better to do and is there within so many seconds goes
/// along, up to this many times: of twice as many only half as many fall.
const PLENTY: f32 = 2.5;
const NEARBY: f32 = 15.;
/// With everyone at home counting for less than this part of a band, nobody goes
/// out to it: they wait in the city for those who are being trained.
const HOPELESS: f32 = 0.75;
/// Intruders this near a town center have come for the city.
const AT_THE_GATES: f32 = 14.;
/// And those this near to so many of its citizens for them. Help has to be
/// there in so many seconds: two horsemen kill a dozen in half a minute.
const AMONG_THEM: f32 = 10.;
const HUNTED: usize = 3;
const CITIZENS_LAST: f32 = 45.;
/// Those who can't keep up with horsemen nor shoot at them are only sent
/// after some if nobody better is less than this many seconds further off.
const CANT_CATCH: f32 = 10.;
/// Nobody is called back for a city that stands this long, in seconds: those
/// who are trained meanwhile will do.
const STANDS: f32 = 90.;
/// And nobody who gets there more than this long after it is too late.
const TOO_LATE: f32 = 20.;

/// Intruders who have come together.
pub(super) struct Band<'u> {
    who: Vec<&'u UnitView>,
    /// What they are worth ([`Turn::worth`]), together and by kind and tier.
    worth: f32,
    kinds: BTreeMap<(UnitType, u8), f32>,
    /// For those who have come for one of its cities, how long that stands,
    /// in seconds.
    city: Option<f32>,
    /// Whether they are among its citizens.
    hunts: bool,
}

impl Band<'_> {
    /// How far the nearest of them is from `at`, and who that is.
    fn nearest(&self, at: Point) -> (f32, &UnitView) {
        let far = self.who.iter().map(|u| (apart(u.point(), at), *u));
        far.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))
            .expect("a band has somebody in it")
    }

    /// How long it can leave them to what they are doing, in seconds, if that
    /// is worth calling anybody back for.
    fn leaves(&self) -> Option<f32> {
        let citizens = self.hunts.then_some(CITIZENS_LAST);
        self.city.into_iter().chain(citizens).min_by(f32::total_cmp)
    }

    /// Whether all of them ride.
    fn rides(&self) -> bool {
        self.who.iter().all(|u| RIDDEN.contains(&u.unit_type))
    }
}

/// What it does about those on its land.
#[derive(Debug, Default)]
pub(super) struct Answer {
    /// Whom each of the soldiers it needs goes for, and where that one is.
    pub meets: BTreeMap<EntityId, (EntityId, Point)>,
    /// The same for those who go along unless they set out.
    pub helps: BTreeMap<EntityId, (EntityId, Point)>,
    /// Where those wait who are too few to go.
    pub waits: BTreeMap<EntityId, Point>,
    /// The band at a city or among its citizens that those at home can't
    /// deal with, by its place among the bands, and what they lack for it.
    short: Option<(usize, f32)>,
}

impl Answer {
    /// Whether the rest of its army is free to set out: not while they hide.
    pub(super) fn lets_go(&self) -> bool {
        self.waits.is_empty()
    }
}

fn apart(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

impl Turn<'_> {
    fn unit_def(&self, u: &UnitView) -> Option<&crate::data::UnitDef> {
        let defs = &self.rules.data.unit_defs;
        defs.for_tier(u.unit_type, u.tier)
    }

    /// What a soldier counts for in a fight: what it costs, for the health it
    /// has left.
    fn worth(&self, u: &UnitView) -> f32 {
        let price = self.unit_def(u).map_or(0, |def| def.cost.total());
        price as f32 * u.health as f32 / 100.
    }

    /// What it counts for against `band`: more against those it beats.
    fn counts(&self, u: &UnitView, band: &Band, modifiers: &Modifiers) -> f32 {
        let defs = &self.rules.data.unit_defs;
        let all: f32 = band
            .kinds
            .iter()
            .map(|(kind, worth)| {
                worth * muster::counts_for(defs, (u.unit_type, u.tier), modifiers, *kind)
            })
            .sum();
        self.worth(u) * all / band.worth.max(1.)
    }

    /// How long `u` takes for `far` tiles, in seconds.
    fn takes(&self, u: &UnitView, far: f32) -> f32 {
        far / self.unit_def(u).map_or(1., |def| def.speed).max(0.1)
    }

    /// Those of `rivals` who have come onto its land, by who is together,
    /// with whoever is right behind them: an army crosses the border one
    /// after another. First those who are at a city or among its citizens,
    /// where that is over soonest before the others, then the strongest.
    pub(super) fn bands<'u>(&self, rivals: &[&'u UnitView]) -> Vec<Band<'u>> {
        let mut groups: Vec<Vec<&'u UnitView>> = Vec::new();
        for &u in rivals {
            let with = |v: &&UnitView| apart(u.point(), v.point()) <= TOGETHER;
            let (near, mut others): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|group| group.iter().any(|v| with(&v)));
            let mut group: Vec<_> = near.into_iter().flatten().collect();
            group.push(u);
            others.push(group);
            groups = others;
        }
        let is_here = |u: &&UnitView| {
            let owner = self.rules.territory.owner_at(u.x, u.z);
            owner == Some(self.player)
        };
        groups.retain(|group| group.iter().any(|u| is_here(&u)));
        let mut bands: Vec<Band> = groups.into_iter().map(|who| self.band(who)).collect();
        let first = |band: &Band| band.who.iter().map(|u| u.id).min();
        bands.sort_by(|a, b| {
            let leaves = |band: &Band| band.leaves().unwrap_or(f32::MAX);
            leaves(a)
                .total_cmp(&leaves(b))
                .then(b.worth.total_cmp(&a.worth))
                .then(first(a).cmp(&first(b)))
        });
        bands
    }

    fn band<'u>(&self, who: Vec<&'u UnitView>) -> Band<'u> {
        let mut kinds = BTreeMap::new();
        for u in &who {
            *kinds.entry((u.unit_type, u.tier)).or_insert(0.) += self.worth(u);
        }
        let mut band = Band {
            who,
            worth: kinds.values().sum(),
            kinds,
            city: None,
            hunts: false,
        };
        let falls = self.towns().filter_map(|town| {
            let armor = self.def(town.building_type)?.armor;
            let at_it = |u: &&&UnitView| apart(u.point(), town.point()) <= AT_THE_GATES;
            let blows: f32 = band
                .who
                .iter()
                .filter(at_it)
                .filter_map(|u| self.unit_def(u))
                .map(|def| {
                    let blow = def.damage_to_building(armor, 0) as f32;
                    blow * 20. / def.attack_cooldown_ticks.max(1) as f32
                })
                .sum();
            (blows > 0.).then(|| town.hit_points as f32 / blows)
        });
        let is_hunted = |u: &&UnitView| {
            let is_out = u.unit_type == UnitType::Citizen && u.inside.is_none();
            is_out && u.owner == self.player && band.nearest(u.point()).0 <= AMONG_THEM
        };
        let hunts = self.view.units.iter().filter(is_hunted).count() >= HUNTED;
        (band.city, band.hunts) = (falls.min_by(f32::total_cmp), hunts);
        band
    }

    /// Who of `guard`, its soldiers at home, goes for which of `bands`, each
    /// with as many as it takes, those who are there soonest, and with those
    /// who are left over and near.
    pub(super) fn answer(&self, guard: &[&UnitView], bands: &[Band]) -> Answer {
        let mut answer = Answer::default();
        if bands.is_empty() {
            return answer;
        }
        let modifiers = self.modifiers();
        let mut fights = Vec::new();
        for (index, band) in bands.iter().enumerate() {
            let counts = |u: &UnitView| self.counts(u, band, &modifiers);
            let (mut there, mut free) = (0., Vec::new());
            for u in guard {
                let (far, foe) = band.nearest(u.point());
                if !self.same_ground(u.point(), foe.point()) {
                    continue;
                }
                if u.engaged {
                    if far <= AT_GRIPS {
                        there += counts(u);
                    }
                } else if u.health > 35 && !answer.meets.contains_key(&u.id) {
                    let ranged = self.unit_def(u).is_some_and(|def| def.attack_range > 2.);
                    let slow = band.rides() && !ranged && !RIDDEN.contains(&u.unit_type);
                    let late = if slow { CANT_CATCH } else { 0. };
                    free.push((self.takes(u, far) + late, *u, (foe.id, foe.point())));
                }
            }
            free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
            let all = there + free.iter().map(|(_, u, _)| counts(u)).sum::<f32>();
            if band.leaves().is_some() && all < band.worth && answer.short.is_none() {
                answer.short = Some((index, band.worth * ENOUGH - all));
            }
            if band.leaves().is_none() && all < band.worth * HOPELESS {
                for (_, u, _) in free {
                    if let Some(town) = self.closest_town(u.point()) {
                        answer.waits.insert(u.id, town.point());
                    }
                }
                continue;
            }
            free.retain(|(_, u, foe)| {
                let needed = there < band.worth * ENOUGH;
                if needed {
                    there += counts(u);
                    answer.waits.remove(&u.id);
                    answer.meets.insert(u.id, *foe);
                }
                !needed
            });
            free.retain(|(takes, ..)| *takes <= NEARBY);
            fights.push((band, there, free));
        }
        for (band, mut there, near) in fights {
            for (_, u, foe) in near {
                let busy = answer.meets.contains_key(&u.id) || answer.waits.contains_key(&u.id);
                if busy || answer.helps.contains_key(&u.id) {
                    continue;
                }
                if there >= band.worth * PLENTY {
                    break;
                }
                there += self.counts(u, band, &modifiers);
                answer.helps.insert(u.id, foe);
            }
        }
        answer
    }

    /// Who of `field`, its army away from home, is called back to a city or
    /// to citizens that those at home can't keep: as many as that lacks,
    /// those who are there soonest, and where to. Nobody if the city stands
    /// long enough without them, or it is over long before they come.
    pub(super) fn called_back(
        &self,
        field: &[&UnitView],
        answer: &Answer,
        bands: &[Band],
    ) -> Option<(Vec<EntityId>, Point)> {
        let (index, lacks) = answer.short?;
        let band = &bands[index];
        let leaves = band.leaves().filter(|leaves| *leaves < STANDS)?;
        let at = band.who[0].point();
        let modifiers = self.modifiers();
        let mut way: Vec<(f32, &UnitView)> = field
            .iter()
            .filter(|u| u.health > 35)
            .map(|u| (self.takes(u, apart(u.point(), at)), *u))
            .filter(|(takes, _)| *takes <= leaves + TOO_LATE)
            .collect();
        way.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        let (mut called, mut help) = (Vec::new(), 0.);
        for (_, u) in way {
            if help >= lacks {
                break;
            }
            help += self.counts(u, band, &modifiers);
            called.push(u.id);
        }
        // Too few to make the difference stay with the others.
        (help >= lacks / 2.).then_some((called, at))
    }
}
