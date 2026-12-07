//! Walls: a line of wall a player draws along their own border, a tile at a
//! time, with gates in it that open for them and stay shut to everyone
//! else.
//!
//! The player picks two places by their border; [`wall_plan`] finds the
//! shortest way between them along it (through their [`on_border`] tiles,
//! four ways from tile to tile, so the wall has no gaps a unit could slip
//! through diagonally) and lays a piece on each tile of the way that
//! nothing stands on. Something that stands in the way (a building, a tree,
//! a peak) closes the line itself, and a tile with no wall stays open. A
//! coast needs no wall: only land facing someone else's land, or no one's,
//! is border.
//!
//! Gates come by themselves: a piece is a gate where a road crosses the
//! line, and then wherever the line has gone [`GATE_EVERY`] tiles without
//! one and the ground either side of it is open. The sim and the client's
//! placement ghost both plan with this, so they agree.

use std::collections::{HashMap, VecDeque};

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

/// What stands on a tile, as a wall sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallGround {
    /// Nothing: a piece of wall may go there.
    Open,
    /// Something that doesn't stop a walker (a farm, an oil seep, a rare
    /// site): no wall goes there, and no gate beside it.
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
            for tile in footprint_tiles(occupant.size, occupant.x, occupant.z) {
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
/// the way whose `ground` is open, in order from `from`. `road` is whether
/// a road crosses a tile. `None` if the two are not joined by the border
/// within [`MAX_WALL_TILES`]. A way with nowhere open on it is an empty
/// plan.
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
    let way = border_way(from, to, border)?;
    // Whether a walker could stand on a tile beside the line.
    let open =
        |(x, z): (i32, i32)| map.terrain(x, z) == Terrain::Land && ground(x, z) == WallGround::Open;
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
        let straight = i > 0
            && i + 1 < way.len()
            && match (way[i - 1], way[i + 1]) {
                (a, b) if a.1 == tile.1 && b.1 == tile.1 => {
                    open((tile.0, tile.1 + 1)) && open((tile.0, tile.1 - 1))
                }
                (a, b) if a.0 == tile.0 && b.0 == tile.0 => {
                    open((tile.0 + 1, tile.1)) && open((tile.0 - 1, tile.1))
                }
                _ => false,
            };
        let gate = crossed || (since >= GATE_EVERY && straight);
        if gate {
            since = 0;
        }
        pieces.push(WallPiece { tile, gate });
    }
    Some(pieces)
}

/// The shortest way from `from` to `to` through tiles that are `border`,
/// four ways from tile to tile, both ends included (steps tried in
/// [`STEPS`] order, so the same way every time). `None` if there is none
/// within [`MAX_WALL_TILES`].
fn border_way(
    from: (i32, i32),
    to: (i32, i32),
    border: impl Fn((i32, i32)) -> bool,
) -> Option<Vec<(i32, i32)>> {
    // Looked up, never iterated.
    let mut came_from: HashMap<(i32, i32), ((i32, i32), usize)> = HashMap::new();
    came_from.insert(from, (from, 0));
    let mut queue = VecDeque::from([from]);
    while let Some(tile) = queue.pop_front() {
        if tile == to {
            let mut way = vec![to];
            let mut at = to;
            while at != from {
                at = came_from[&at].0;
                way.push(at);
            }
            way.reverse();
            return Some(way);
        }
        let steps = came_from[&tile].1;
        if steps + 1 >= MAX_WALL_TILES {
            continue;
        }
        for (dx, dz) in STEPS {
            let next = (tile.0 + dx, tile.1 + dz);
            if !came_from.contains_key(&next) && border(next) {
                came_from.insert(next, (tile, steps + 1));
                queue.push_back(next);
            }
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
