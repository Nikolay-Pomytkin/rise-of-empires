//! National borders: the land each player's town centers claim.
//!
//! Every finished town center claims the tiles within [`BORDER_RADIUS`] of
//! it. Where claims overlap, the nearer town center wins, and an exact tie
//! goes to the older one (lower entity id). Players may only build inside
//! their own borders, and enemy units inside them suffer attrition.
//!
//! Each finished town center is also a *city*, with a smaller city border
//! ([`CITY_RADIUS`]). Most buildings must stand inside a city border, and a
//! city's granary and lumber mill boost the farms and lumber camps inside it.
//!
//! City bastions extend the whole border ([`push_borders`]). A castle on
//! the frontier can only claim a small patch of otherwise neutral ground.
//!
//! The sim enforces this and the client draws it, so both compute it here,
//! with deterministic arithmetic only.

use crate::ids::PlayerId;

/// How far a town center's border reaches, in tiles.
pub const BORDER_RADIUS: f32 = 22.0;

/// Maximum extra tiles beyond a city's normal national border at a castle.
pub const FRONTIER_PUSH: u32 = 3;
/// Keep the extension close to the castle, even along a wide border.
const FRONTIER_RADIUS: f32 = 6.0;

/// How far a city's own border reaches from its town center, in tiles.
pub const CITY_RADIUS: f32 = 13.0;

/// How many cities (town centers) a player may have before any research
/// raises the limit: the one they start with. Civic research at a library
/// allows more.
pub const BASE_CITY_LIMIT: u32 = 1;

/// A town center or a frontier castle claiming land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Claim {
    /// Entity id, for tie-breaking (older wins).
    pub id: u64,
    pub owner: PlayerId,
    pub x: f32,
    pub z: f32,
    /// How far its border reaches, in tiles: [`BORDER_RADIUS`] plus what
    /// its owner has researched.
    pub radius: f32,
    /// A frontier belongs to a real town center. It has no city district.
    pub frontier_of: Option<u64>,
}

impl Claim {
    /// A claim with the usual border.
    pub fn new(id: u64, owner: PlayerId, x: f32, z: f32) -> Self {
        Self {
            id,
            owner,
            x,
            z,
            radius: BORDER_RADIUS,
            frontier_of: None,
        }
    }

    /// Only a castle on land already backed by a town can extend it. Cap
    /// its reach against that town's border after city bonuses, never the
    /// extension of another castle. A disc wholly inside adds nothing.
    pub fn frontier(cities: &[Claim], id: u64, owner: PlayerId, x: f32, z: f32) -> Option<Self> {
        let mut best: Option<(&Claim, f32)> = None;
        for city in cities.iter().filter(|c| c.is_city()) {
            let d = crate::distance(city.x, city.z, x, z);
            if d <= city.radius && best.is_none_or(|(other, dist)| (d, city.id) < (dist, other.id))
            {
                best = Some((city, d));
            }
        }
        let (city, distance) = best?;
        let inset = city.radius - distance;
        if city.owner != owner || distance <= CITY_RADIUS || inset >= FRONTIER_RADIUS {
            return None;
        }
        Some(Self {
            id,
            owner,
            x,
            z,
            radius: FRONTIER_RADIUS.min(inset + FRONTIER_PUSH as f32),
            frontier_of: Some(city.id),
        })
    }

    pub fn is_city(&self) -> bool {
        self.frontier_of.is_none()
    }

    /// Resolve cities first, then fill neutral tiles in castle id order.
    pub fn priority(&self) -> (bool, u64) {
        (!self.is_city(), self.id)
    }
}

/// A finished building that pushes its city's border out (a castle).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bastion {
    pub owner: PlayerId,
    pub x: f32,
    pub z: f32,
    /// How much further the border reaches, in tiles.
    pub tiles: f32,
}

/// Push each claim out by its city's bastions: a bastion belongs to the
/// nearest claim of its owner's whose centre is within [`CITY_RADIUS`] (the
/// lower id on a tie), by position alone, and a claim grows by the largest
/// push among its bastions, not their sum. A bastion with no such claim
/// pushes nothing. The sim (`territory_system`) and the client both call
/// this, so borders agree.
pub fn push_borders(claims: &mut [Claim], bastions: &[Bastion]) {
    let limit = CITY_RADIUS * CITY_RADIUS;
    let mut push = vec![0.0f32; claims.len()];
    for bastion in bastions {
        let mut best: Option<(usize, f32, u64)> = None;
        for (index, claim) in claims.iter().enumerate() {
            if claim.owner != bastion.owner {
                continue;
            }
            let (dx, dz) = (bastion.x - claim.x, bastion.z - claim.z);
            let d2 = dx * dx + dz * dz;
            if d2 > limit {
                continue;
            }
            let better = best.is_none_or(|(_, b, id)| d2 < b || (d2 == b && claim.id < id));
            if better {
                best = Some((index, d2, claim.id));
            }
        }
        if let Some((index, ..)) = best {
            push[index] = push[index].max(bastion.tiles);
        }
    }
    for (claim, push) in claims.iter_mut().zip(push) {
        claim.radius += push;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Territory {
    half: i32,
    side: usize,
    /// Owning player id per tile, 0 for unclaimed. Row-major by z, then x.
    owners: Vec<u8>,
    /// Towns first, then frontier castles, each group in id order.
    claims: Vec<Claim>,
}

impl Territory {
    /// Territory for a map of `half` tiles either side of the centre.
    pub fn compute(half: i32, claims: &[Claim]) -> Self {
        let half = half.max(0);
        let side = (half * 2 + 1) as usize;
        let mut claims = claims.to_vec();
        claims.sort_by_key(Claim::priority);

        let mut owners = vec![0u8; side * side];
        let mut best = vec![f32::INFINITY; side * side];
        for claim in &claims {
            let reach = claim.radius.ceil() as i32;
            let limit = claim.radius * claim.radius;
            let (cx, cz) = (claim.x.round() as i32, claim.z.round() as i32);
            for z in (cz - reach).max(-half)..=(cz + reach).min(half) {
                for x in (cx - reach).max(-half)..=(cx + reach).min(half) {
                    let (dx, dz) = (x as f32 - claim.x, z as f32 - claim.z);
                    let d2 = dx * dx + dz * dz;
                    let i = (z + half) as usize * side + (x + half) as usize;
                    // Only towns compete by distance. A frontier can never
                    // displace a town or an earlier castle, even up close.
                    if d2 <= limit && (owners[i] == 0 || (claim.is_city() && d2 < best[i])) {
                        best[i] = d2;
                        owners[i] = claim.owner.0;
                    }
                }
            }
        }
        Self {
            half,
            side,
            owners,
            claims,
        }
    }

    /// All claims in resolution order, including the local frontier extensions.
    pub fn claims(&self) -> &[Claim] {
        &self.claims
    }

    /// Only town centers can grant a city district or hold captured land.
    pub fn cities(&self) -> impl Iterator<Item = &Claim> {
        self.claims.iter().take_while(|c| c.is_city())
    }

    pub fn half(&self) -> i32 {
        self.half
    }

    /// Who owns tile (x, z), if anyone.
    pub fn owner(&self, x: i32, z: i32) -> Option<PlayerId> {
        // `unsigned_abs`, as `i32::MIN.abs()` is still negative and would pass.
        let half = self.half.unsigned_abs();
        if x.unsigned_abs() > half || z.unsigned_abs() > half || self.owners.is_empty() {
            return None;
        }
        let i = (z + self.half) as usize * self.side + (x + self.half) as usize;
        match self.owners[i] {
            0 => None,
            id => Some(PlayerId(id)),
        }
    }

    /// How many tiles each player holds that pass `keep` (their land, for
    /// taxation: `keep` is whether a tile is land).
    pub fn tiles_held(
        &self,
        keep: impl Fn(i32, i32) -> bool,
    ) -> std::collections::BTreeMap<PlayerId, u32> {
        let mut held = std::collections::BTreeMap::new();
        if self.owners.is_empty() {
            return held;
        }
        for z in -self.half..=self.half {
            for x in -self.half..=self.half {
                let i = (z + self.half) as usize * self.side + (x + self.half) as usize;
                let id = self.owners[i];
                if id != 0 && keep(x, z) {
                    *held.entry(PlayerId(id)).or_default() += 1;
                }
            }
        }
        held
    }

    /// Who owns the tile under grid position (x, z).
    pub fn owner_at(&self, x: f32, z: f32) -> Option<PlayerId> {
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        self.owner((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
    }

    /// The city of `player` whose border contains grid position (x, z): the
    /// nearest of their town centers within [`CITY_RADIUS`], the older one on
    /// a tie. Only on the player's own land: where an enemy border has taken
    /// the ground, it belongs to no city of theirs.
    pub fn city_at(&self, player: PlayerId, x: f32, z: f32) -> Option<&Claim> {
        if self.owner_at(x, z) != Some(player) {
            return None;
        }
        let limit = CITY_RADIUS * CITY_RADIUS;
        let mut best: Option<(&Claim, f32)> = None;
        // Claims are sorted by id, so strictly-nearer keeps the older on a tie.
        for claim in self.cities().filter(|c| c.owner == player) {
            let (dx, dz) = (x - claim.x, z - claim.z);
            let d2 = dx * dx + dz * dz;
            if d2 <= limit && best.is_none_or(|(_, b)| d2 < b) {
                best = Some((claim, d2));
            }
        }
        best.map(|(claim, _)| claim)
    }

    /// The claim (town center) of `player` that holds grid position (x, z):
    /// the nearest of their claims that reaches it, on land that is theirs.
    /// When a city is captured, what stands on its land goes with it.
    pub fn claim_holding(&self, player: PlayerId, x: f32, z: f32) -> Option<&Claim> {
        if self.owner_at(x, z) != Some(player) {
            return None;
        }
        let mut best: Option<(&Claim, f32)> = None;
        for claim in self.cities().filter(|c| c.owner == player) {
            let (dx, dz) = (x - claim.x, z - claim.z);
            let d2 = dx * dx + dz * dz;
            if d2 <= claim.radius * claim.radius && best.is_none_or(|(_, b)| d2 < b) {
                best = Some((claim, d2));
            }
        }
        if let Some((city, _)) = best {
            return Some(city);
        }
        // A building on an extension goes with the castle's supporting city.
        // Match the tile used by owner_at, including for half-tile placements.
        let (tx, tz) = ((x + 0.5).floor(), (z + 0.5).floor());
        let id = self
            .claims
            .iter()
            .find(|c| {
                !c.is_city() && c.owner == player && crate::distance(tx, tz, c.x, c.z) <= c.radius
            })?
            .frontier_of?;
        self.cities().find(|city| city.id == id)
    }

    /// The claim (town center) of `player` nearest grid position (x, z),
    /// however far: for a piece of their wall past their border, which goes
    /// with that city (the lowest id on a tie).
    pub fn nearest_claim(&self, player: PlayerId, x: f32, z: f32) -> Option<&Claim> {
        let mut best: Option<(&Claim, f32)> = None;
        for claim in self.cities().filter(|c| c.owner == player) {
            let (dx, dz) = (x - claim.x, z - claim.z);
            let d2 = dx * dx + dz * dz;
            let nearer = best.is_none_or(|(b, bd)| d2 < bd || (d2 == bd && claim.id < b.id));
            if nearer {
                best = Some((claim, d2));
            }
        }
        best.map(|(claim, _)| claim)
    }

    /// Tiles owned by each player, indexed by player id (index 0 counts
    /// unclaimed tiles), counting only tiles for which `counts` is true.
    pub fn tally(&self, counts: impl Fn(i32, i32) -> bool) -> Vec<u32> {
        let mut tally = vec![0u32; 256];
        for z in -self.half..=self.half {
            for x in -self.half..=self.half {
                if self.owners.is_empty() || !counts(x, z) {
                    continue;
                }
                let i = (z + self.half) as usize * self.side + (x + self.half) as usize;
                tally[usize::from(self.owners[i])] += 1;
            }
        }
        tally
    }

    /// Whether `player` owns every one of `tiles`.
    pub fn covers(&self, player: PlayerId, tiles: impl IntoIterator<Item = (i32, i32)>) -> bool {
        tiles
            .into_iter()
            .all(|(x, z)| self.owner(x, z) == Some(player))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: PlayerId = PlayerId(1);
    const P2: PlayerId = PlayerId(2);

    fn claim(id: u64, owner: PlayerId, x: f32, z: f32) -> Claim {
        Claim::new(id, owner, x, z)
    }

    #[test]
    fn a_wider_border_claims_more_land() {
        let mut wide = claim(1, P1, 0.0, 0.0);
        wide.radius = BORDER_RADIUS + 3.0;
        let territory = Territory::compute(40, &[wide]);
        let edge = BORDER_RADIUS as i32;
        assert_eq!(territory.owner(edge + 2, 0), Some(P1));
        assert_eq!(territory.owner(edge + 4, 0), None);
        let usual = Territory::compute(40, &[claim(1, P1, 0.0, 0.0)]);
        assert_eq!(usual.owner(edge + 2, 0), None);
    }

    #[test]
    fn a_town_center_claims_a_disc() {
        let territory = Territory::compute(40, &[claim(1, P1, 0.0, 0.0)]);
        assert_eq!(territory.owner(0, 0), Some(P1));
        assert_eq!(territory.owner(22, 0), Some(P1));
        assert_eq!(territory.owner(23, 0), None);
        // A circle, not a square: (16, 16) is about 22.6 tiles away.
        assert_eq!(territory.owner(15, 16), Some(P1));
        assert_eq!(territory.owner(16, 16), None);
        assert_eq!(territory.owner_at(f32::NAN, 0.0), None);
    }

    #[test]
    fn cities_are_smaller_discs_inside_the_borders() {
        let territory = Territory::compute(60, &[claim(1, P1, 0.0, 0.0), claim(2, P1, 15.0, 0.0)]);
        assert_eq!(territory.city_at(P1, -9.0, 0.0).map(|c| c.id), Some(1));
        assert_eq!(territory.city_at(P1, 0.0, 14.0), None);
        // Nearer city wins; exactly between them, the older one.
        assert_eq!(territory.city_at(P1, 8.0, 0.0).map(|c| c.id), Some(2));
        assert_eq!(territory.city_at(P1, 7.5, 0.0).map(|c| c.id), Some(1));
        assert_eq!(territory.city_at(P2, 0.0, 0.0), None);
        assert!(territory.city_at(P1, 9.0, 0.0).is_some());
        assert!(territory.city_at(P1, 24.0, 0.0).is_some());
        // National land, but outside every city.
        assert_eq!(territory.owner(0, 16), Some(P1));
        assert_eq!(territory.city_at(P1, 0.0, 16.0), None);
    }

    #[test]
    fn an_enemy_border_takes_ground_out_of_a_city() {
        // The enemy town center 12 tiles away wins the tiles nearer to it,
        // including some within 9 tiles of ours.
        let territory = Territory::compute(60, &[claim(1, P1, 0.0, 0.0), claim(2, P2, 12.0, 0.0)]);
        assert_eq!(territory.owner(8, 0), Some(P2));
        assert_eq!(territory.city_at(P1, 8.0, 0.0), None);
        assert_eq!(territory.city_at(P1, 5.0, 0.0).map(|c| c.id), Some(1));
        assert_eq!(territory.city_at(P2, 8.0, 0.0).map(|c| c.id), Some(2));
    }

    #[test]
    fn overlapping_claims_split_by_distance() {
        let territory =
            Territory::compute(40, &[claim(2, P2, 10.0, 0.0), claim(1, P1, -10.0, 0.0)]);
        assert_eq!(territory.owner(-3, 0), Some(P1));
        assert_eq!(territory.owner(3, 0), Some(P2));
        // Exactly between them: the older town center keeps it.
        assert_eq!(territory.owner(0, 0), Some(P1));
        assert!(territory.covers(P1, [(-10, 0), (-9, 1)]));
        assert!(!territory.covers(P1, [(-1, 0), (1, 0)]));
    }

    fn bastion(owner: PlayerId, x: f32, z: f32, tiles: f32) -> Bastion {
        Bastion { owner, x, z, tiles }
    }

    #[test]
    fn a_bastion_pushes_its_own_citys_border() {
        let mut claims = [claim(1, P1, 0.0, 0.0), claim(2, P1, 40.0, 0.0)];
        push_borders(&mut claims, &[bastion(P1, 5.0, 0.0, 4.0)]);
        assert_eq!(claims[0].radius, BORDER_RADIUS + 4.0);
        assert_eq!(claims[1].radius, BORDER_RADIUS);
        let territory = Territory::compute(80, &claims);
        let edge = BORDER_RADIUS as i32;
        assert_eq!(territory.owner(-edge - 3, 0), Some(P1));
        assert_eq!(territory.owner(-edge - 5, 0), None);
    }

    #[test]
    fn the_largest_push_counts_not_the_sum() {
        let mut claims = [claim(1, P1, 0.0, 0.0)];
        push_borders(
            &mut claims,
            &[bastion(P1, 5.0, 0.0, 4.0), bastion(P1, -5.0, 0.0, 3.0)],
        );
        assert_eq!(claims[0].radius, BORDER_RADIUS + 4.0);
    }

    #[test]
    fn a_bastion_counts_only_for_its_owners_city_within_reach() {
        let mut claims = [claim(1, P1, 0.0, 0.0), claim(2, P2, 10.0, 0.0)];
        // Another player's bastion doesn't push this city, even nearer.
        push_borders(&mut claims, &[bastion(P2, 1.0, 0.0, 4.0)]);
        assert_eq!(claims[0].radius, BORDER_RADIUS);
        assert_eq!(claims[1].radius, BORDER_RADIUS + 4.0);
        // Beyond the city's reach, it pushes nothing.
        let mut claims = [claim(1, P1, 0.0, 0.0)];
        push_borders(&mut claims, &[bastion(P1, CITY_RADIUS + 0.5, 0.0, 4.0)]);
        assert_eq!(claims[0].radius, BORDER_RADIUS);
        // No city of its owner's at all.
        let mut claims = [claim(1, P2, 0.0, 0.0)];
        push_borders(&mut claims, &[bastion(P1, 0.0, 0.0, 4.0)]);
        assert_eq!(claims[0].radius, BORDER_RADIUS);
    }

    #[test]
    fn a_bastion_between_two_cities_goes_to_the_nearer_then_the_older() {
        let mut claims = [claim(2, P1, 0.0, 0.0), claim(1, P1, 20.0, 0.0)];
        push_borders(&mut claims, &[bastion(P1, 9.0, 0.0, 4.0)]);
        assert_eq!(
            (claims[0].radius, claims[1].radius),
            (BORDER_RADIUS + 4.0, BORDER_RADIUS)
        );
        // Exactly between them: the lower id, whatever the order.
        let mut claims = [claim(2, P1, 0.0, 0.0), claim(1, P1, 20.0, 0.0)];
        push_borders(&mut claims, &[bastion(P1, 10.0, 0.0, 4.0)]);
        assert_eq!(
            (claims[0].radius, claims[1].radius),
            (BORDER_RADIUS, BORDER_RADIUS + 4.0)
        );
    }

    #[test]
    fn a_frontier_only_pushes_locally_and_cannot_chain_or_form_a_city() {
        let town = claim(10, P1, 0.0, 0.0);
        let castle = Claim::frontier(&[town], 20, P1, 19.5, 0.0).unwrap();
        let land = Territory::compute(50, &[castle, town]);
        assert_eq!(land.owner(25, 0), Some(P1));
        assert_eq!(land.owner(26, 0), None);
        assert_eq!(land.owner(0, 23), None);
        assert_eq!(land.owner(-23, 0), None);
        assert_eq!(land.city_at(P1, 19.5, 0.0), None);
        assert_eq!(land.nearest_claim(P1, 25.0, 0.0), Some(&town));
        assert_eq!(land.claim_holding(P1, 25.0, 0.0), Some(&town));
        assert_eq!(land.cities().count(), 1);
        assert!(Claim::frontier(land.claims(), 30, P1, 23.0, 0.0).is_none());
        assert!(Claim::frontier(&[town], 30, P1, CITY_RADIUS, 0.0).is_none());
        assert!(Claim::frontier(&[town], 30, P2, 19.0, 0.0).is_none());
    }

    #[test]
    fn a_frontier_yields_to_every_town_and_older_foreign_frontiers() {
        let left = claim(10, P1, 0.0, 0.0);
        let right = claim(11, P2, 46.0, 0.0);
        let first = Claim::frontier(&[left, right], 1, P1, 19.0, 0.0).unwrap();
        let second = Claim::frontier(&[left, right], 2, P2, 27.0, 0.0).unwrap();
        let land = Territory::compute(70, &[second, right, first, left]);
        assert_eq!(land.owner(22, 0), Some(P1));
        assert_eq!(land.owner(23, 0), Some(P1));
        assert_eq!(land.owner(24, 0), Some(P2));
        assert_eq!(land, Territory::compute(70, &[left, first, right, second]));
        let lost = Territory::compute(70, &[left, right, second]);
        assert_eq!(lost.owner(23, 0), Some(P2));
    }

    #[test]
    fn no_claims_means_no_borders() {
        let territory = Territory::compute(10, &[]);
        assert_eq!(territory.owner(0, 0), None);
        assert_eq!(Territory::default().owner(0, 0), None);
    }

    /// A client may put any number in an order: `i32::MIN` has no positive
    /// counterpart, and must be off the map like the rest.
    #[test]
    fn no_tile_number_is_too_far_to_ask_about() {
        let territory = Territory::compute(40, &[claim(1, P1, 0.0, 0.0)]);
        for far in [i32::MIN, i32::MIN + 1, -41, 41, i32::MAX] {
            assert_eq!(territory.owner(far, 0), None, "{far}");
            assert_eq!(territory.owner(0, far), None, "{far}");
            assert_eq!(territory.owner(far, far), None, "{far}");
        }
    }
}
