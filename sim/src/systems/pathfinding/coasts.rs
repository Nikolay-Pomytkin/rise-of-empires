//! Landmark distances for long routes around inlets and up winding rivers.
//! The usual straight-line estimate can exhaust the search budget in the
//! open sea before finding a turn upriver. On the three regional maps,
//! cache the cost to reach fixed landmarks over bare terrain. The difference
//! between two such distances bounds the cost of getting from one to the
//! other. Actual movement still checks every cell and obstacle in A*.

use super::{cell_of, Cell, Domain, GameMap, Roads, DIAGONAL, GRID_STEPS, ROAD_DIAGONAL};
use shared::{MapKind, Terrain};
use std::{cell::RefCell, rc::Rc};

const COUNT: usize = 3;
const UNSEEN: u16 = u16::MAX;
// Both road and ground prices have this ratio. Use small units for the
// cached fields and price the trip using the current roads at search time.
const AXIS: u16 = 5;
const CORNER: u16 = 7;

thread_local! {
    static CACHE: RefCell<Option<Rc<Distances>>> = const { RefCell::new(None) };
}

struct Distances {
    digest: u64,
    side: usize,
    cells: Vec<[u16; COUNT]>,
}

impl Distances {
    fn new(map: &GameMap) -> Self {
        // A blocked outer row and column on all sides guard the flood fill.
        let h = map.half();
        let side = ((h * 2 + 1) * GRID_STEPS + 2) as usize;
        let mut terrain = vec![None; side * side];
        let tile = |n: usize| (n - 1) as i32 / GRID_STEPS - h;
        for row in 1..side - 1 {
            for col in 1..side - 1 {
                terrain[row * side + col] = Some(map.terrain(tile(col), tile(row)));
            }
        }

        let mut fields = Self {
            digest: map.terrain_digest(),
            side,
            cells: vec![[UNSEEN; COUNT]; side * side],
        };
        // The mainland and main sea can share storage. Other islands use
        // the ordinary estimate. Seed each successive field at the point
        // farthest from all previous landmarks in the same component.
        let (x, z) = map.starts()[0];
        let mut land = cell_of(x, z);
        let mut water = if map.kind() == MapKind::InlandSea {
            (0, 0)
        } else {
            cell_of(-h as f32, -h as f32)
        };
        let mut east = None;
        if map.kind() == MapKind::Riverlands {
            // Anchor the estimates on both sides of the lower reach and
            // upstream. A point on the outer coast misses the long bend
            // around the springs when the goal is on the opposite bank.
            let z = h / 4 + 1;
            let mut banks = (-h..=h).filter(|&x| map.river(x, z).flow != [0, 0]);
            if let Some(left) = banks.next() {
                let right = banks.next_back().unwrap_or(left);
                if map.terrain(left - 1, z) == Terrain::Land
                    && map.terrain(right + 1, z) == Terrain::Land
                {
                    land = cell_of((left - 1) as f32, z as f32);
                    east = Some(cell_of((right + 1) as f32, z as f32));
                }
            }
            if let Some((x, z)) = (-h..=h).find_map(|z| {
                (-h..=h)
                    .find(|&x| map.river(x, z).flow != [0, 0])
                    .map(|x| (x, z))
            }) {
                water = cell_of(x as f32, z as f32);
            }
        }
        for (at, kind) in [(land, Terrain::Land), (water, Terrain::Water)] {
            let mut origin = fields.index(at).unwrap();
            if terrain[origin] != Some(kind) {
                continue;
            }
            for field in 0..COUNT {
                if field == 1 && kind == Terrain::Land {
                    if let Some(bank) = east {
                        origin = fields.index(bank).unwrap();
                    }
                }
                origin = fields.fill(&terrain, field, origin);
            }
        }
        fields
    }

    /// Dijkstra with integer costs. The maximum edge weight is seven, so
    /// only eight consecutive costs need live buckets (Dial's algorithm).
    fn fill(&mut self, terrain: &[Option<Terrain>], field: usize, origin: usize) -> usize {
        let mut buckets: [Vec<usize>; CORNER as usize + 1] = Default::default();
        self.cells[origin][field] = 0;
        buckets[0].push(origin);
        let mut next = origin;
        let mut farthest = 0;
        let mut pending = 1;
        let mut cost = 0u16;
        let side = self.side;
        while pending != 0 {
            let Some(i) = buckets[cost as usize % buckets.len()].pop() else {
                cost += 1;
                continue;
            };
            pending -= 1;
            if self.cells[i][field] != cost {
                continue;
            }
            let nearest = *self.cells[i][..=field].iter().min().unwrap();
            if nearest > farthest {
                farthest = nearest;
                next = i;
            }
            let mut relax = |j: usize, step: u16| {
                let d = cost.saturating_add(step);
                if terrain[i] == terrain[j] && d < self.cells[j][field] {
                    self.cells[j][field] = d;
                    buckets[d as usize % buckets.len()].push(j);
                    pending += 1;
                }
            };
            for j in [i - side, i - 1, i + 1, i + side] {
                relax(j, AXIS);
            }
            // Match the no-corner-cutting rule used by the actual search.
            for row in [i - side, i + side] {
                if terrain[row] != terrain[i] {
                    continue;
                }
                if terrain[i - 1] == terrain[i] {
                    relax(row - 1, CORNER);
                }
                if terrain[i + 1] == terrain[i] {
                    relax(row + 1, CORNER);
                }
            }
        }
        next
    }

    fn index(&self, cell: Cell) -> Option<usize> {
        let half = self.side as i32 / 2;
        let (x, z) = (cell.0 + half, cell.1 + half);
        (x >= 0 && z >= 0 && x < self.side as i32 && z < self.side as i32)
            .then(|| z as usize * self.side + x as usize)
    }

    fn at(&self, cell: Cell) -> [u16; COUNT] {
        self.index(cell).map_or([UNSEEN; COUNT], |i| self.cells[i])
    }
}

pub(super) struct Guide {
    distances: Rc<Distances>,
    field: usize,
    end: u16,
    max_saving: u32,
}

impl Guide {
    pub(super) fn new(
        map: &GameMap,
        roads: &Roads,
        domain: Domain,
        start: Cell,
        goal: Cell,
    ) -> Option<Self> {
        if domain == Domain::Amphibious
            || !matches!(
                map.kind(),
                MapKind::Riverlands | MapKind::InlandSea | MapKind::TwinBays
            )
        {
            return None;
        }
        let distances = CACHE.with_borrow_mut(|cache| {
            if cache
                .as_ref()
                .is_none_or(|m| m.digest != map.terrain_digest())
            {
                *cache = Some(Rc::new(Distances::new(map)));
            }
            Rc::clone(cache.as_ref().unwrap())
        });
        let end = distances.at(goal);
        let from = distances.at(start);
        // Use a point beyond the goal. A landmark behind the start would
        // reward moving away in any direction, including into a dead end.
        let field = (0..COUNT)
            .filter(|&i| from[i] != UNSEEN && from[i] > end[i])
            .max_by_key(|&i| from[i] - end[i])?;
        // A cheapest path never pays for the same cell twice. Even on
        // diagonals the total discount cannot exceed this much.
        let max_saving = if domain == Domain::Sea {
            0
        } else {
            roads.network().len() as u32 * GRID_STEPS.pow(2) as u32 * (DIAGONAL - ROAD_DIAGONAL)
        };
        Some(Self {
            distances,
            field,
            end: end[field],
            max_saving,
        })
    }

    pub(super) fn bound(&self, cell: Cell, long: bool) -> u32 {
        let here = self.distances.at(cell)[self.field];
        if here == UNSEEN {
            return 0;
        }
        let delta = u32::from(here.saturating_sub(self.end));
        let ground = delta * (DIAGONAL / u32::from(CORNER));
        if self.max_saving == 0 {
            return ground;
        }
        let road = delta * (ROAD_DIAGONAL / u32::from(CORNER));
        // Short searches need a consistent estimate for early termination.
        if long {
            road.max(ground.saturating_sub(self.max_saving))
        } else {
            road
        }
    }

    pub(super) fn end_distance(&self) -> u32 {
        u32::from(self.end) * (DIAGONAL / u32::from(CORNER))
    }
}
