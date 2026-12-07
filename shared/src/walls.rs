//! Walls: a line of wall a player draws along their own border, a tile at a
//! time, with gates in it that open for them and stay shut to everyone
//! else.
//!
//! The player picks two places by their border; [`wall_plan`] finds the
//! shortest way between them along it (through their [`on_border`] tiles,
//! four ways from tile to tile, so the wall has no gaps a unit could slip
//! through diagonally) and lays a piece on each tile of the way that
//! nothing stands on. Something solid in the way (a building, a tree, a
//! peak) closes the line itself. Something people walk over (a farm, an
//! oil seep, a rare site and the ground its merchants camp on) would leave
//! a gap, so the way goes round it: round its far side, on no one's land
//! up to [`PAST_BORDER`] tiles past the border, so it ends up inside the
//! wall; where that side is closed (someone else's land, water), round its
//! near side on the player's own land, with a gate in the way round so
//! their own can still get to it; and only where neither will do does the
//! line cross it and leave the gap. A coast needs no wall: only land facing
//! someone else's land, or no one's, is border.
//!
//! Gates come by themselves: a piece is a gate where a road crosses the
//! line, in the middle of each way round the near side, and then wherever
//! the line has gone [`GATE_EVERY`] tiles without one and the ground
//! either side of it is open. The sim and the client's placement ghost
//! both plan with this, so they agree.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::ids::PlayerId;
use crate::map::{GameMap, Terrain};
use crate::placement::{footprint_tiles, Occupant, OccupantKind};
use crate::territory::Territory;
use crate::BuildingType;

/// A gate every this many tiles of wall, at most, where there is room for
/// one.
pub const GATE_EVERY: u32 = 10;

/// The longest wall laid in one go, in tiles along it.
pub const MAX_WALL_TILES: usize = 120;

/// How far from where the player pointed a wall's end looks for their
/// border, in tiles.
pub const SNAP_REACH: i32 = 4;

/// How far past their own border a player's wall may go, in tiles (on no
/// one's land, and only to go round something on the border).
pub const PAST_BORDER: i32 = 4;

/// What a tile of the wall's way costs: one along the border, ...
const BORDER_STEP: u32 = 1;
/// ... one past it, going round the far side of something on it that
/// people walk over (so the way keeps to the border wherever it can), ...
const FAR_SIDE_STEP: u32 = 2;
/// ... one inside it, going round the near side, which leaves the thing
/// outside the wall (so only where the far side is much longer, or shut),
/// ...
const NEAR_SIDE_STEP: u32 = 4;
/// ... and one across such a thing, leaving a gap: only where going round
/// would take far more tiles.
const GAP_STEP: u32 = 20;

/// What stands on a tile, as a wall sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallGround {
    /// Nothing: a piece of wall may go there.
    Open,
    /// Something that doesn't stop a walker (a farm, an oil seep, a rare
    /// site and the ring round it its merchants camp on): no wall goes
    /// there, so the wall goes round it.
    Taken,
    /// Something solid: a building, a tree, a peak, a wall.
    Solid,
}

/// What stands on each tile, from everything on the map that a building
/// may not overlap ([`Occupant`]s), for [`wall_plan`].
#[derive(Debug, Clone, Default)]
pub struct TileGround {
    /// Looked up, never iterated.
    tiles: HashMap<(i32, i32), WallGround>,
}

impl TileGround {
    pub fn new(occupants: &[Occupant]) -> Self {
        let mut tiles: HashMap<(i32, i32), WallGround> = HashMap::new();
        for occupant in occupants {
            let solid = match occupant.kind {
                OccupantKind::Building(kind) => kind != BuildingType::Farm,
                OccupantKind::Resource(resource) => resource.solid_half() > 0.0,
                OccupantKind::Rare => false,
            };
            let ground = if solid {
                WallGround::Solid
            } else {
                WallGround::Taken
            };
            // A rare site keeps the ring of tiles round it, where its
            // merchants camp (`rares::spot`), clear of wall too.
            let size = match occupant.kind {
                OccupantKind::Rare => occupant.size + 2,
                _ => occupant.size,
            };
            for tile in footprint_tiles(size, occupant.x, occupant.z) {
                let here = tiles.entry(tile).or_insert(ground);
                if ground == WallGround::Solid {
                    *here = WallGround::Solid;
                }
            }
        }
        Self { tiles }
    }

    /// What stands on tile (x, z).
    pub fn at(&self, x: i32, z: i32) -> WallGround {
        self.tiles.get(&(x, z)).copied().unwrap_or(WallGround::Open)
    }
}

/// A piece of a planned wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallPiece {
    pub tile: (i32, i32),
    pub gate: bool,
}

/// Whether tile (x, z) is on `player`'s border: their own land, beside land
/// (on any of the eight sides) that is not theirs.
pub fn on_border(map: &GameMap, territory: &Territory, player: PlayerId, x: i32, z: i32) -> bool {
    if territory.owner(x, z) != Some(player) || map.terrain(x, z) != Terrain::Land {
        return false;
    }
    let half = map.half();
    (-1..=1).any(|dz| {
        (-1..=1).any(|dx| {
            let (nx, nz) = (x + dx, z + dz);
            (dx, dz) != (0, 0)
                && nx.abs() <= half
                && nz.abs() <= half
                && map.terrain(nx, nz) == Terrain::Land
                && territory.owner(nx, nz) != Some(player)
        })
    })
}

/// Whether a piece of `player`'s wall may stand on tile (x, z), as far as
/// whose land it is goes: their own, or no one's within [`PAST_BORDER`]
/// tiles of their own.
pub fn may_stand(territory: &Territory, player: PlayerId, x: i32, z: i32) -> bool {
    match territory.owner(x, z) {
        Some(owner) => owner == player,
        None => (-PAST_BORDER..=PAST_BORDER).any(|dz| {
            (-PAST_BORDER..=PAST_BORDER).any(|dx| territory.owner(x + dx, z + dz) == Some(player))
        }),
    }
}

/// The tile of `player`'s border nearest map position (x, z), within
/// [`SNAP_REACH`] tiles of it (the lowest z, then x, on a tie).
pub fn snap_to_border(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    x: f32,
    z: f32,
) -> Option<(i32, i32)> {
    if !x.is_finite() || !z.is_finite() {
        return None;
    }
    let (cx, cz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
    let mut best: Option<(i32, (i32, i32))> = None;
    for dz in -SNAP_REACH..=SNAP_REACH {
        for dx in -SNAP_REACH..=SNAP_REACH {
            let d = dx * dx + dz * dz;
            if d > SNAP_REACH * SNAP_REACH || best.is_some_and(|(b, _)| d >= b) {
                continue;
            }
            let tile = (cx + dx, cz + dz);
            if on_border(map, territory, player, tile.0, tile.1) {
                best = Some((d, tile));
            }
        }
    }
    best.map(|(_, tile)| tile)
}

/// The four steps from tile to tile, in the order the search takes them.
const STEPS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// The wall `player` would lay along their border from tile `from` to tile
/// `to` (each one of their [`on_border`] tiles): a piece on every tile of
/// the way whose `ground` is open, in order from `from`. The way keeps to
/// the border, and goes round what its `ground` calls [`WallGround::Taken`]
/// (see the module's notes). `road` is whether a road crosses a tile. `None` if the two are not joined by the
/// border within [`MAX_WALL_TILES`]. A way with nowhere open on it is an
/// empty plan.
pub fn wall_plan(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    from: (i32, i32),
    to: (i32, i32),
    ground: impl Fn(i32, i32) -> WallGround,
    road: impl Fn(i32, i32) -> bool,
) -> Option<Vec<WallPiece>> {
    let border = |(x, z): (i32, i32)| on_border(map, territory, player, x, z);
    if !border(from) || !border(to) {
        return None;
    }
    let taken = |(x, z): (i32, i32)| ground(x, z) == WallGround::Taken;
    let half = map.half();
    let cost = |tile: (i32, i32)| {
        let (x, z) = tile;
        if x.abs() > half || z.abs() > half {
            return None;
        }
        if border(tile) {
            return Some(if taken(tile) { GAP_STEP } else { BORDER_STEP });
        }
        // Off the border: only right beside something to go round.
        let beside = (-1..=1).any(|dz| (-1..=1).any(|dx| taken((x + dx, z + dz))));
        if !beside || taken(tile) || map.terrain(x, z) != Terrain::Land {
            return None;
        }
        match territory.owner(x, z) {
            Some(owner) if owner == player => Some(NEAR_SIDE_STEP),
            None if may_stand(territory, player, x, z) => Some(FAR_SIDE_STEP),
            _ => None,
        }
    };
    let way = wall_way(from, to, cost)?;
    // Whether a walker could stand on a tile beside the line.
    let open =
        |(x, z): (i32, i32)| map.terrain(x, z) == Terrain::Land && ground(x, z) == WallGround::Open;
    // Whether a walker could cross it (a farm or a rare site's ground too).
    let walkable = |(x, z): (i32, i32)| {
        map.terrain(x, z) == Terrain::Land && ground(x, z) != WallGround::Solid
    };
    // The tiles either side of the line at way[i], across it, if it runs
    // straight there.
    let across = |i: usize| -> Option<[(i32, i32); 2]> {
        let tile = way[i];
        if i == 0 || i + 1 >= way.len() {
            return None;
        }
        match (way[i - 1], way[i + 1]) {
            (a, b) if a.1 == tile.1 && b.1 == tile.1 => {
                Some([(tile.0, tile.1 + 1), (tile.0, tile.1 - 1)])
            }
            (a, b) if a.0 == tile.0 && b.0 == tile.0 => {
                Some([(tile.0 + 1, tile.1), (tile.0 - 1, tile.1)])
            }
            _ => None,
        }
    };
    // A gate in each way round the near side, as near its middle as there
    // is a straight piece with ground to walk on either side: what it goes
    // round is left outside the wall, and the player's own must still get
    // to it. (Off the border, a way runs all inside or all past it: from
    // one to the other is a border tile.)
    let mut round_gates = Vec::new();
    let mut i = 0;
    while i < way.len() {
        if border(way[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < way.len() && !border(way[i]) {
            i += 1;
        }
        if territory.owner(way[start].0, way[start].1) != Some(player) {
            continue;
        }
        let middle = (start + i - 1) as i64;
        let best = (start..i)
            .filter(|&j| ground(way[j].0, way[j].1) == WallGround::Open)
            .filter(|&j| across(j).is_some_and(|sides| sides.iter().all(|&t| walkable(t))))
            .min_by_key(|&j| ((2 * j as i64 - middle).abs(), j));
        round_gates.extend(best);
    }
    let mut pieces = Vec::new();
    // Tiles since the last gate (or since the start: half the stretch, so
    // even a short wall gets one in its middle).
    let mut since = GATE_EVERY / 2;
    for (i, &tile) in way.iter().enumerate() {
        since += 1;
        if ground(tile.0, tile.1) != WallGround::Open {
            continue;
        }
        let crossed = road(tile.0, tile.1);
        // A gate in a straight stretch, with open ground either side to
        // walk through to.
        let straight = across(i).is_some_and(|sides| sides.iter().all(|&t| open(t)));
        let gate = crossed || round_gates.contains(&i) || (since >= GATE_EVERY && straight);
        if gate {
            since = 0;
        }
        pieces.push(WallPiece { tile, gate });
    }
    Some(pieces)
}

/// The cheapest way from `from` to `to`, each tile costing what `cost`
/// says (`None`: not on the way), four ways from tile to tile, both ends
/// included. Ties go to the tile found first (steps tried in [`STEPS`]
/// order), so it is the same way every time. `None` if there is none
/// within [`MAX_WALL_TILES`] tiles.
fn wall_way(
    from: (i32, i32),
    to: (i32, i32),
    cost: impl Fn((i32, i32)) -> Option<u32>,
) -> Option<Vec<(i32, i32)>> {
    // Each tile reached: the tile before it, the cost so far and the tiles
    // so far. Looked up, never iterated.
    let mut best: HashMap<(i32, i32), ((i32, i32), u32, usize)> = HashMap::new();
    best.insert(from, (from, 0, 1));
    // Cheapest first, then first found.
    let mut queue = BinaryHeap::from([Reverse((0u32, 0u32, from))]);
    let mut found = 0u32;
    while let Some(Reverse((spent, _, tile))) = queue.pop() {
        let (_, known, tiles) = best[&tile];
        if spent > known {
            continue;
        }
        if tile == to {
            let mut way = vec![to];
            let mut at = to;
            while at != from {
                at = best[&at].0;
                way.push(at);
            }
            way.reverse();
            return Some(way);
        }
        if tiles >= MAX_WALL_TILES {
            continue;
        }
        for (dx, dz) in STEPS {
            let next = (tile.0 + dx, tile.1 + dz);
            let Some(step) = cost(next) else {
                continue;
            };
            let total = spent + step;
            if best.get(&next).is_some_and(|&(_, known, _)| known <= total) {
                continue;
            }
            best.insert(next, (tile, total, tiles + 1));
            found += 1;
            queue.push(Reverse((total, found, next)));
        }
    }
    None
}

/// Which way a gate at `tile` faces, from the wall pieces beside it
/// (`walled`): `true` when the wall runs along x (so the way through runs
/// along z). A gate with wall on both axes, or none, runs along x.
pub fn runs_along_x(tile: (i32, i32), walled: impl Fn(i32, i32) -> bool) -> bool {
    let along_x = walled(tile.0 + 1, tile.1) || walled(tile.0 - 1, tile.1);
    let along_z = walled(tile.0, tile.1 + 1) || walled(tile.0, tile.1 - 1);
    along_x || !along_z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapKind;
    use crate::territory::Claim;

    /// An open map all land, with player 1 holding a disc round the middle.
    fn world() -> (GameMap, Territory) {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let claims = [Claim {
            radius: 12.0,
            ..Claim::new(1, PlayerId(1), 0.0, 0.0)
        }];
        let territory = Territory::compute(map.half(), &claims);
        (map, territory)
    }

    #[test]
    fn the_border_is_a_ring_one_or_two_tiles_wide() {
        let (map, territory) = world();
        let me = PlayerId(1);
        // The edge of the disc, straight out along x.
        assert!(on_border(&map, &territory, me, 12, 0));
        assert!(!on_border(&map, &territory, me, 10, 0));
        assert!(!on_border(&map, &territory, me, 13, 0));
        assert!(!on_border(&map, &territory, me, 0, 0));
        // Someone else's border is not.
        assert!(!on_border(&map, &territory, PlayerId(2), 12, 0));
    }

    #[test]
    fn a_wall_follows_the_border_without_diagonal_gaps() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let from = snap_to_border(&map, &territory, me, 14.0, 0.0).unwrap();
        let to = snap_to_border(&map, &territory, me, 0.0, 14.0).unwrap();
        let plan = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            |_, _| WallGround::Open,
            |_, _| false,
        )
        .unwrap();
        assert_eq!(plan.first().unwrap().tile, from);
        assert_eq!(plan.last().unwrap().tile, to);
        for pair in plan.windows(2) {
            let (a, b) = (pair[0].tile, pair[1].tile);
            assert_eq!((a.0 - b.0).abs() + (a.1 - b.1).abs(), 1, "{a:?} {b:?}");
        }
        for piece in &plan {
            assert!(on_border(&map, &territory, me, piece.tile.0, piece.tile.1));
        }
        // A quarter of the way round: gates, but not many.
        let gates = plan.iter().filter(|p| p.gate).count();
        assert!(gates >= 1 && gates <= plan.len() / GATE_EVERY as usize + 1);
    }

    #[test]
    fn a_road_gets_a_gate_and_what_stands_in_the_way_gets_no_wall() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let (from, to) = ((12, 0), (0, 12));
        let open = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            |_, _| WallGround::Open,
            |_, _| false,
        )
        .unwrap();
        let (tree, road) = (open[5].tile, open[2].tile);
        let plan = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            |x, z| {
                if (x, z) == tree {
                    WallGround::Solid
                } else {
                    WallGround::Open
                }
            },
            |x, z| (x, z) == road,
        )
        .unwrap();
        let tiles: Vec<(i32, i32)> = plan.iter().map(|p| p.tile).collect();
        assert!(!tiles.contains(&tree));
        assert_eq!(tiles.len(), open.len() - 1);
        assert!(plan.iter().any(|p| p.tile == road && p.gate));
    }

    /// [`world`], with player 2 holding a disc right beside player 1's east
    /// side, so the land past it there is someone else's.
    fn neighbours() -> (GameMap, Territory) {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let claims = [
            Claim {
                radius: 12.0,
                ..Claim::new(1, PlayerId(1), 0.0, 0.0)
            },
            Claim {
                radius: 12.0,
                ..Claim::new(2, PlayerId(2), 25.0, 0.0)
            },
        ];
        let territory = Territory::compute(map.half(), &claims);
        (map, territory)
    }

    /// A wall up player 1's east side, from about (12, -7) to (12, 7),
    /// past whatever `ground` says is there.
    fn east_wall((map, territory): &(GameMap, Territory), ground: &TileGround) -> Vec<WallPiece> {
        let me = PlayerId(1);
        let from = snap_to_border(map, territory, me, 12.0, -7.0).unwrap();
        let to = snap_to_border(map, territory, me, 12.0, 7.0).unwrap();
        wall_plan(
            map,
            territory,
            me,
            from,
            to,
            |x, z| ground.at(x, z),
            |_, _| false,
        )
        .unwrap()
    }

    /// A rare site on player 1's east border, at (11, 0).
    fn site_on_the_border() -> TileGround {
        TileGround::new(&[Occupant {
            x: 11.0,
            z: 0.0,
            size: crate::SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        }])
    }

    /// Every piece on open ground, each beside the next: no gap.
    fn assert_unbroken(plan: &[WallPiece], ground: &TileGround) {
        for piece in plan {
            assert_eq!(ground.at(piece.tile.0, piece.tile.1), WallGround::Open);
        }
        for pair in plan.windows(2) {
            let (a, b) = (pair[0].tile, pair[1].tile);
            assert_eq!((a.0 - b.0).abs() + (a.1 - b.1).abs(), 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_rare_site_keeps_the_ring_its_merchants_camp_on_clear_of_wall() {
        let ground = site_on_the_border();
        for index in 0..crate::MERCHANT_SPOTS {
            let (x, z) = crate::rares::spot((11.0, 0.0), index);
            let tile = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
            assert_eq!(ground.at(tile.0, tile.1), WallGround::Taken, "{tile:?}");
        }
        assert_eq!(ground.at(11, 3), WallGround::Open);
    }

    #[test]
    fn a_wall_goes_round_the_far_side_of_a_rare_site_on_the_border() {
        let world = world();
        let (map, territory) = &world;
        let me = PlayerId(1);
        assert!(on_border(map, territory, me, 12, 0));
        let ground = site_on_the_border();
        let plan = east_wall(&world, &ground);
        assert_unbroken(&plan, &ground);
        // Past the border, on no one's land and not far past it.
        let past: Vec<&WallPiece> = plan
            .iter()
            .filter(|p| territory.owner(p.tile.0, p.tile.1) != Some(me))
            .collect();
        assert!(!past.is_empty());
        for piece in &past {
            assert_eq!(territory.owner(piece.tile.0, piece.tile.1), None);
            assert!(may_stand(territory, me, piece.tile.0, piece.tile.1));
        }
        // The site and its ring inside: the wall runs east of every tile of
        // it.
        for z in -2..=2 {
            for x in 9..=13 {
                assert_eq!(ground.at(x, z), WallGround::Taken);
                assert!(
                    plan.iter().any(|p| p.tile.1 == z && p.tile.0 > x),
                    "({x}, {z}) is outside"
                );
            }
        }
    }

    #[test]
    fn where_the_far_side_is_someone_elses_a_wall_goes_round_the_near_side_with_a_gate() {
        let world = neighbours();
        let (map, territory) = &world;
        let me = PlayerId(1);
        assert_eq!(territory.owner(13, 0), Some(PlayerId(2)));
        let ground = site_on_the_border();
        let plan = east_wall(&world, &ground);
        assert_unbroken(&plan, &ground);
        // Never on player 2's land: round the inside of the site.
        for piece in &plan {
            assert_eq!(territory.owner(piece.tile.0, piece.tile.1), Some(me));
        }
        let inside: Vec<&WallPiece> = plan
            .iter()
            .filter(|p| !on_border(map, territory, me, p.tile.0, p.tile.1))
            .collect();
        assert!(!inside.is_empty());
        // With a gate in the way round, onto the site's ground, so the
        // player's merchants can get to it.
        let gate = inside.iter().find(|p| p.gate).expect("a gate to the site");
        let (gx, gz) = gate.tile;
        assert!([(gx + 1, gz), (gx - 1, gz), (gx, gz + 1), (gx, gz - 1)]
            .iter()
            .any(|&(x, z)| ground.at(x, z) == WallGround::Taken));
    }

    #[test]
    fn a_wall_leaves_a_gap_only_where_there_is_no_short_way_round() {
        let walled_off = neighbours();
        let (map, territory) = &walled_off;
        // A long, narrow field from the middle out to the border, with
        // player 2's land past it: going round would be most of the way to
        // the middle and back.
        let field = |to: i32| {
            TileGround::new(
                &(0..=to)
                    .map(|x| Occupant {
                        x: x as f32,
                        z: 0.0,
                        size: 1,
                        kind: OccupantKind::Building(BuildingType::Farm),
                        owner: Some(PlayerId(1)),
                        claimed: false,
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let ground = field(12);
        let plan = east_wall(&walled_off, &ground);
        for piece in &plan {
            assert!(on_border(
                map,
                territory,
                PlayerId(1),
                piece.tile.0,
                piece.tile.1
            ));
            assert_eq!(ground.at(piece.tile.0, piece.tile.1), WallGround::Open);
        }
        // Without the field, one more piece: the gap.
        assert_eq!(
            plan.len() + 1,
            east_wall(&walled_off, &TileGround::default()).len()
        );
        // With no one's land past it, the wall steps round its end instead.
        let open = world();
        let ground = field(12);
        assert_unbroken(&east_wall(&open, &ground), &ground);
    }

    #[test]
    fn a_wall_goes_past_the_border_only_a_little_and_never_onto_someone_elses_land() {
        let (_, territory) = neighbours();
        let me = PlayerId(1);
        // Player 1's disc reaches x = -12 going west, where no one is.
        assert!(may_stand(&territory, me, 0, 0));
        assert!(may_stand(&territory, me, -12 - PAST_BORDER, 0));
        assert!(!may_stand(&territory, me, -12 - PAST_BORDER - 1, 0));
        assert!(!may_stand(&territory, me, 13, 0));
    }

    #[test]
    fn no_wall_off_the_border() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let open = |_: i32, _: i32| WallGround::Open;
        let no_road = |_: i32, _: i32| false;
        assert!(wall_plan(&map, &territory, me, (0, 0), (12, 0), open, no_road).is_none());
        // Too far round in one go.
        let far = wall_plan(&map, &territory, me, (12, 0), (-12, 0), open, no_road);
        assert!(far.is_none() || far.unwrap().len() <= MAX_WALL_TILES);
        assert!(snap_to_border(&map, &territory, me, 0.0, 0.0).is_none());
    }

    #[test]
    fn a_gate_faces_across_its_wall() {
        let walled = |tiles: &'static [(i32, i32)]| move |x: i32, z: i32| tiles.contains(&(x, z));
        assert!(runs_along_x((0, 0), walled(&[(1, 0), (-1, 0)])));
        assert!(!runs_along_x((0, 0), walled(&[(0, 1), (0, -1)])));
        assert!(runs_along_x((0, 0), walled(&[])));
    }
}
