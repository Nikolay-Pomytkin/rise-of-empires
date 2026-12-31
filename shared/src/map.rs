//! Generated terrain: which tiles are land and which are water, and the
//! climate (biome) each is drawn in.
//!
//! The map is generated from the match seed, so the sim and anything that
//! replays it get the same tiles. Generation uses only integer hashing and
//! basic float arithmetic (`+ - * /`, `sqrt`, `floor`), which give the same
//! results on every platform, native or WebAssembly.
//!
//! Biomes are looks only: they never change land, water, starts or
//! resources, so every player gets as fair a map in the snow as on grass.

use serde::{Deserialize, Serialize};

use crate::hash::StateHasher;
use crate::SkirmishSetup;

/// Where a unit may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Domain {
    /// Dry land only.
    #[default]
    Land,
    /// Land, and water too, rowing a little boat: a land unit whose owner
    /// has a dockyard.
    Amphibious,
    /// Water only: ships and fishing boats.
    Sea,
    /// Over anything: aircraft. They fly by their own rules
    /// ([`crate::air`]), with no paths to plan.
    Air,
}

impl Domain {
    /// Whether a unit of this domain may be at grid position (x, z).
    pub fn allows(self, map: &GameMap, x: f32, z: f32) -> bool {
        match self {
            Domain::Land => map.is_land(x, z),
            Domain::Amphibious | Domain::Air => map.on_map(x, z),
            Domain::Sea => map.on_map(x, z) && !map.is_land(x, z),
        }
    }
}

/// What a tile is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Terrain {
    Water = 0,
    Land = 1,
}

/// The climate a tile is drawn in. Presentation only: the sim gives every
/// biome the same rules.
///
/// Winter and desert never touch; temperate land or sea always lies between
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum Biome {
    /// Grass, sandy coasts and blue sea.
    #[default]
    Temperate = 0,
    /// Snow, frozen shores and cold, dark sea.
    Winter = 1,
    /// Dunes, pale shores and turquoise sea.
    Desert = 2,
}

impl Biome {
    pub const ALL: [Biome; 3] = [Biome::Temperate, Biome::Winter, Biome::Desert];

    /// Lower-case name, as art names use it (`grass_winter`,
    /// `tree_0_desert`). Temperate art has no suffix.
    pub fn key(self) -> &'static str {
        match self {
            Biome::Temperate => "temperate",
            Biome::Winter => "winter",
            Biome::Desert => "desert",
        }
    }
}

mod coasts;
mod legacy;
mod openings;
mod regions;
mod waterways;

/// The generator saved alongside the seed. Old games keep their terrain and resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Geography {
    #[default]
    Original,
    Varied,
    /// Varied terrain with the starting ridge at the capital's city limit.
    CityMines,
}

impl Geography {
    pub const CURRENT: Self = Self::CityMines;
}

fn original_downstream() -> [i32; 2] {
    [0, 1]
}

/// Where the first cities are founded. Old saved setups always started by water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Opening {
    Inland,
    #[default]
    Waterside,
    Random,
}

impl Opening {
    pub const ALL: [Self; 3] = [Self::Inland, Self::Waterside, Self::Random];

    pub fn label(self) -> &'static str {
        match self {
            Self::Inland => "Inland",
            Self::Waterside => "Waterside",
            Self::Random => "Random",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Inland => "Start away from water. Expand to the coast to build a dockyard.",
            Self::Waterside => "Start with water inside your first city's borders.",
            Self::Random => "One roll for everyone. 70% Inland, 30% Waterside.",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|opening| opening.label().eq_ignore_ascii_case(text.trim()))
    }

    /// Roll once per match, independently of the terrain generator's RNG.
    pub fn resolve(self, seed: u64) -> Self {
        match self {
            Self::Random if Rng(seed ^ 0x6f70_656e_696e_6773).next() % 10 < 7 => Self::Inland,
            Self::Random => Self::Waterside,
            opening => opening,
        }
    }
}

/// Flow of the water at this tile. Affects rendering only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiverTile {
    /// Downstream (x,z), in signed normalized bytes. Zero away from the river.
    pub flow: [i8; 2],
}

/// Map layouts the generator knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MapKind {
    /// One large island for each empire, separated by water channels, with
    /// ocean around the edge of the map.
    #[default]
    #[serde(alias = "Continents")]
    Islands,
    /// Two great land masses, west and east, split by a wide channel running
    /// north to south. Players alternate sides.
    EastWest,
    /// The same turned on its side: north and south, split by a channel
    /// running east to west.
    NorthSouth,
    /// Land everywhere. Useful for tests and sandbox play.
    Open,
    Riverlands,
    InlandSea,
    TwinBays,
}

impl MapKind {
    /// The maps a player can pick for a match.
    pub const CHOICES: [Self; 6] = [
        Self::Islands,
        Self::EastWest,
        Self::NorthSouth,
        Self::Riverlands,
        Self::InlandSea,
        Self::TwinBays,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapKind::Islands => "Islands",
            MapKind::EastWest => "East–West",
            MapKind::NorthSouth => "North–South",
            MapKind::Open => "Open Land",
            Self::Riverlands => "Riverlands",
            Self::InlandSea => "Inland Sea",
            Self::TwinBays => "Twin Bays",
        }
    }

    /// The map named `text`, ignoring case, spaces and dashes:
    /// "islands", "east-west", "NorthSouth", "open".
    pub fn parse(text: &str) -> Option<MapKind> {
        let squash = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| c.to_ascii_lowercase())
                .collect()
        };
        let wanted = squash(text);
        Self::CHOICES
            .into_iter()
            .chain([Self::Open])
            .find(|kind| squash(&format!("{kind:?}")) == wanted || squash(kind.label()) == wanted)
    }

    /// One line for the match settings screen.
    pub fn describe(self) -> &'static str {
        match self {
            MapKind::Islands => "An island for every empire, with the sea between",
            MapKind::EastWest => "Two great lands, west and east, split by a channel",
            MapKind::NorthSouth => "Two great lands, north and south, split by a channel",
            MapKind::Open => "Land everywhere",
            Self::Riverlands => {
                "A river with one or two sources that ships can enter from the sea."
            }
            Self::InlandSea => "A sea with one to four islands and room to march around it.",
            Self::TwinBays => "Two deep bays on the same or different shores of a broad mainland.",
        }
    }
}

/// Width of the guaranteed water channel between two continents, in tiles.
const CHANNEL: f32 = 14.0;
/// Ocean kept clear along the map edge, in tiles.
const EDGE_OCEAN: f32 = 14.0;
/// Every start position has dry land at least this far around it, in tiles.
const START_CLEARANCE: f32 = 14.0;
/// Starts are kept at least this far apart, in tiles, so two bases never
/// share their cleared land. (Every layout guarantees it; tests check.)
pub const START_SPACING: f32 = 50.0;
/// A start has natural dry land (before any clearing) at least this far
/// around it, so it is never by the coast, a lake or the map's edge.
const START_ROOM: f32 = 14.0;
/// How far a start's coast is, in tiles, along one of the compass
/// directions: just past its dry land and well inside its borders
/// ([`crate::BORDER_RADIUS`]), so a dockyard fits there from the start.
const COAST_REACH: [f32; 2] = [15.0, 16.0];
/// Random spots tried for each start before settling for one inland, and
/// then for its middle.
const START_TRIES: usize = 48;

/// Unit vectors for the eight compass directions, written out so no
/// platform's trigonometry can change a map.
const COMPASS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (0.0, 1.0),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-1.0, 0.0),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (0.0, -1.0),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
];

/// Whether `land` (the terrain before any clearing) is dry at (x, z) and
/// all round it out to [`START_ROOM`], sampled on two rings.
fn roomy(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    land(x, z)
        && [START_ROOM * 0.5, START_ROOM].iter().all(|&reach| {
            COMPASS
                .iter()
                .all(|&(dx, dz)| land(x + dx * reach, z + dz * reach))
        })
}

/// Whether `land` has water [`COAST_REACH`] from (x, z) along one of the
/// compass directions: a shore within reach of a start's borders.
fn coastal(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    COMPASS.iter().any(|&(dx, dz)| {
        COAST_REACH
            .iter()
            .any(|&reach| !land(x + dx * reach, z + dz * reach))
    })
}

/// `land` on whole tiles, the way the finished map is sampled
/// ([`GameMap::is_land`]).
fn tile_land(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    land((x + 0.5).floor(), (z + 0.5).floor())
}

/// A spot [`COAST_REACH`] inland from the first water found walking from
/// `from` along compass direction `direction` (at most `reach` tiles).
fn back_from_shore(
    rng: &mut Rng,
    land: &impl Fn(f32, f32) -> bool,
    from: (f32, f32),
    direction: usize,
    reach: f32,
) -> (f32, f32) {
    let (dx, dz) = COMPASS[direction % COMPASS.len()];
    let back = COAST_REACH[(rng.next() % COAST_REACH.len() as u64) as usize];
    let mut step = 0.0;
    while step < reach && tile_land(land, from.0 + dx * step, from.1 + dz * step) {
        step += 1.0;
    }
    (from.0 + dx * (step - back), from.1 + dz * (step - back))
}

/// A start near `middle`: the first of [`START_TRIES`] random spots from
/// `by_shore` that is [`roomy`], [`coastal`] and [`START_SPACING`] from
/// every start in `taken`; failing that, the first from `inland` that is
/// roomy and apart; failing that, `middle` itself.
fn random_start(
    rng: &mut Rng,
    middle: (f32, f32),
    taken: &[(f32, f32)],
    land: &impl Fn(f32, f32) -> bool,
    mut by_shore: impl FnMut(&mut Rng) -> (f32, f32),
    mut inland: impl FnMut(&mut Rng) -> (f32, f32),
) -> (f32, f32) {
    let apart = |(x, z): (f32, f32)| {
        taken.iter().all(|&(tx, tz)| {
            let (dx, dz) = (x - tx, z - tz);
            (dx * dx + dz * dz).sqrt() >= START_SPACING
        })
    };
    let tiles = |x: f32, z: f32| tile_land(land, x, z);
    for _ in 0..START_TRIES {
        let (x, z) = by_shore(rng);
        let spot = (x.floor(), z.floor());
        if roomy(&tiles, spot.0, spot.1) && coastal(&tiles, spot.0, spot.1) && apart(spot) {
            return spot;
        }
    }
    for _ in 0..START_TRIES {
        let (x, z) = inland(rng);
        let spot = (x.floor(), z.floor());
        if roomy(&tiles, spot.0, spot.1) && apart(spot) {
            return spot;
        }
    }
    middle
}
/// The generator always places at least this many starts.
const MIN_STARTS: usize = 2;
/// Most starts a map can hold: one per player in a full match.
pub const MAX_STARTS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameMap {
    kind: MapKind,
    #[serde(default)]
    geography: Geography,
    #[serde(default)]
    opening: Opening,
    /// Tiles run from `-half` to `half` on both axes.
    half: i32,
    side: usize,
    /// Row-major by z, then x.
    tiles: Vec<Terrain>,
    /// Only Riverlands needs a current field.
    #[serde(default)]
    river: Vec<RiverTile>,
    /// Cardinal direction toward the river mouth, for bank and current effects.
    #[serde(default = "original_downstream")]
    downstream: [i32; 2],
    /// Player start positions (grid x, z), on land, one per player in
    /// player order.
    starts: Vec<(f32, f32)>,
    /// Whether they are fair ([`SkirmishSetup::fair_starts`]).
    #[serde(default)]
    fair: bool,
    /// Climate of each tile, row-major like `tiles`. Looks only.
    #[serde(default)]
    biomes: Vec<Biome>,
    /// Fingerprint of the land, water and starts alone.
    #[serde(default)]
    terrain_digest: u64,
    /// Fingerprint of everything, biomes too.
    digest: u64,
}

impl GameMap {
    /// Generate a map with the usual two start positions.
    pub fn generate(kind: MapKind, seed: u64, half: i32) -> Self {
        Self::generate_for_players(kind, seed, half, MIN_STARTS)
    }

    /// Generate a map with a start position for each of `players` players
    /// (between two and [`MAX_STARTS`]). The layout depends on the number of
    /// players: an islands map has one island each.
    pub fn generate_for_players(kind: MapKind, seed: u64, half: i32, players: usize) -> Self {
        Self::generate_with_opening(kind, seed, half, players, Opening::Waterside)
    }

    /// The map of the match `setup` describes.
    pub fn for_match(setup: &SkirmishSetup, seed: u64, half: i32) -> Self {
        let players = usize::from(setup.player_count());
        let fair = setup.fair_starts;
        Self::with_geography(
            setup.map,
            seed,
            half,
            players,
            setup.opening,
            fair,
            setup.geography,
        )
    }

    /// [`Self::generate_for_players`] with a choice of opening. These two
    /// leave [`SkirmishSetup::fair_starts`] off.
    pub fn generate_with_opening(
        kind: MapKind,
        seed: u64,
        half: i32,
        players: usize,
        opening: Opening,
    ) -> Self {
        Self::lay_out(kind, seed, half, players, opening, false)
    }

    /// The map for a skirmish of `players`, whose starts are `fair` or not.
    pub fn lay_out(
        kind: MapKind,
        seed: u64,
        half: i32,
        players: usize,
        opening: Opening,
        fair: bool,
    ) -> Self {
        Self::with_geography(kind, seed, half, players, opening, fair, Geography::CURRENT)
    }

    /// Replay an existing layout with the generator that first made it.
    pub fn with_geography(
        kind: MapKind,
        seed: u64,
        half: i32,
        players: usize,
        opening: Opening,
        fair: bool,
        geography: Geography,
    ) -> Self {
        // Keep explicitly unbalanced layouts intact. A solo skirmish still
        // gets a city mine even though it skips balancing between players.
        let geography = match (geography, fair) {
            (Geography::CityMines, false) => Geography::Varied,
            _ => geography,
        };
        let legacy = geography == Geography::Original;
        let opening = opening.resolve(seed);
        let half = half.max(1);
        let side = (half * 2 + 1) as usize;
        // Alone, there is nobody to be fair to.
        let fair = fair && players > 1;
        let players = players.clamp(MIN_STARTS, MAX_STARTS);
        let mut river = Vec::new();
        let mut downstream = original_downstream();
        let (tiles, starts) = match kind {
            MapKind::Open => (vec![Terrain::Land; side * side], open_starts(half, players)),
            MapKind::Islands => islands(seed, half, players, fair, legacy),
            MapKind::EastWest => split(seed, half, players, Split::EastWest, legacy),
            MapKind::NorthSouth => split(seed, half, players, Split::NorthSouth, legacy),
            MapKind::Riverlands | MapKind::InlandSea | MapKind::TwinBays => {
                let (tiles, currents) = if legacy {
                    legacy::generate(kind, seed, half)
                } else {
                    if kind == MapKind::Riverlands {
                        downstream = regions::downstream(seed);
                    }
                    regions::generate(kind, seed, half)
                };
                river = currents;
                (tiles, Vec::new())
            }
        };
        let mut map = Self {
            kind,
            geography,
            opening: if kind == MapKind::Open {
                Opening::Waterside
            } else {
                opening
            },
            half,
            side,
            tiles,
            river,
            downstream,
            starts,
            // The open map keeps its order and all that is on it: the
            // tutorial goes by it.
            fair: fair && kind != MapKind::Open,
            biomes: Vec::new(),
            terrain_digest: 0,
            digest: 0,
        };
        // A bend can leave no beach along a player's allotted stretch of
        // channel. Search the whole bank. Old games keep their original draw.
        let split = matches!(kind, MapKind::EastWest | MapKind::NorthSouth);
        let redraw =
            map.starts.is_empty() || opening == Opening::Inland || (split && (fair || !legacy));
        if kind != MapKind::Open && redraw {
            map.starts = openings::starts(&map, seed, players, opening, fair);
        }
        if map.fair {
            deal(seed, &mut map.starts);
        }
        // Climate comes last and reads only the finished land and water, so
        // it never moves a coast or a start; and resources are placed from
        // the terrain's fingerprint, which leaves it out.
        map.biomes = biomes(&map, seed);
        (map.terrain_digest, map.digest) = map.compute_digests();
        map
    }

    /// The terrain's fingerprint ([`Self::terrain_digest`]), and the whole
    /// map's ([`Self::digest`]): the same, carried on over the biomes.
    fn compute_digests(&self) -> (u64, u64) {
        let mut h = StateHasher::new();
        h.u8(self.kind as u8);
        h.u64(self.half as u64);
        for tile in &self.tiles {
            h.u8(*tile as u8);
        }
        if self.opening == Opening::Inland {
            // Inland opponents plan an expansion towards the sea. Preserve
            // hashes for all maps generated before openings were selectable.
            h.u8(1);
        }
        for (x, z) in &self.starts {
            h.f32(*x);
            h.f32(*z);
        }
        let terrain = h.finish();
        for biome in &self.biomes {
            h.u8(*biome as u8);
        }
        (terrain, h.finish())
    }

    /// Resolved at generation, so opponents can plan their first expansion.
    pub fn opening(&self) -> Opening {
        self.opening
    }

    pub fn kind(&self) -> MapKind {
        self.kind
    }

    /// Also governs where resources can be added around a crowded start.
    pub fn geography(&self) -> Geography {
        self.geography
    }

    /// Tiles run from `-half()` to `half()` on both axes.
    pub fn half(&self) -> i32 {
        self.half
    }

    /// Terrain of the tile at integer grid coordinates. Off the map is water.
    pub fn terrain(&self, x: i32, z: i32) -> Terrain {
        // `unsigned_abs`, as `i32::MIN.abs()` is still negative and would pass.
        let half = self.half.unsigned_abs();
        if x.unsigned_abs() > half || z.unsigned_abs() > half {
            return Terrain::Water;
        }
        let col = (x + self.half) as usize;
        let row = (z + self.half) as usize;
        self.tiles[row * self.side + col]
    }

    /// Unit vector pointing along the river basin toward the sea.
    pub fn downstream(&self) -> [i32; 2] {
        self.downstream
    }

    /// Position along the basin, from the upstream edge (0) to the sea edge (1).
    pub fn river_progress(&self, x: i32, z: i32) -> f32 {
        let [dx, dz] = self.downstream;
        (self.half + x * dx + z * dz) as f32 / (2 * self.half) as f32
    }

    pub fn river(&self, x: i32, z: i32) -> RiverTile {
        if self.river.is_empty()
            || x.unsigned_abs() > self.half as u32
            || z.unsigned_abs() > self.half as u32
        {
            return RiverTile::default();
        }
        self.river[(z + self.half) as usize * self.side + (x + self.half) as usize]
    }

    /// Climate of the tile at integer grid coordinates. Off the map, that of
    /// the nearest tile on its edge, so anything drawn past the edge
    /// matches it.
    pub fn biome(&self, x: i32, z: i32) -> Biome {
        if self.biomes.is_empty() {
            return Biome::Temperate;
        }
        let col = (x.clamp(-self.half, self.half) + self.half) as usize;
        let row = (z.clamp(-self.half, self.half) + self.half) as usize;
        self.biomes[row * self.side + col]
    }

    /// The climates the map has, each once, in [`Biome::ALL`] order: what
    /// its terrain needs drawing in.
    pub fn biomes_present(&self) -> Vec<Biome> {
        if self.biomes.is_empty() {
            return vec![Biome::Temperate];
        }
        let mut seen = [false; Biome::ALL.len()];
        for &biome in &self.biomes {
            seen[biome as usize] = true;
        }
        Biome::ALL
            .into_iter()
            .filter(|&biome| seen[biome as usize])
            .collect()
    }

    /// Climate under grid position (x, z), on the tile [`Self::is_land`]
    /// would read.
    pub fn biome_at(&self, x: f32, z: f32) -> Biome {
        if !x.is_finite() || !z.is_finite() {
            return Biome::Temperate;
        }
        self.biome((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
    }

    /// Whether a unit may stand at grid position (x, z). Tiles are centred on
    /// integer coordinates.
    pub fn is_land(&self, x: f32, z: f32) -> bool {
        if !x.is_finite() || !z.is_finite() {
            return false;
        }
        self.terrain((x + 0.5).floor() as i32, (z + 0.5).floor() as i32) == Terrain::Land
    }

    /// Whether grid position (x, z) is on the map (land or water).
    pub fn on_map(&self, x: f32, z: f32) -> bool {
        if !x.is_finite() || !z.is_finite() {
            return false;
        }
        let (tx, tz) = ((x + 0.5).floor(), (z + 0.5).floor());
        let half = self.half as f32;
        tx.abs() <= half && tz.abs() <= half
    }

    /// The centre of the land tile nearest (x, z), searching outward one
    /// ring of tiles at a time up to `max_rings`. Returns (x, z) unchanged if
    /// it is already on land. Ties go to the first tile found, so the answer
    /// is the same everywhere.
    pub fn nearest_land(&self, x: f32, z: f32, max_rings: i32) -> Option<(f32, f32)> {
        self.nearest_for(Domain::Land, x, z, max_rings)
    }

    /// Like [`Self::nearest_land`], for wherever a unit of `domain` may be:
    /// the nearest water for a ship.
    pub fn nearest_for(
        &self,
        domain: Domain,
        x: f32,
        z: f32,
        max_rings: i32,
    ) -> Option<(f32, f32)> {
        if domain.allows(self, x, z) {
            return Some((x, z));
        }
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let (cx, cz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        for ring in 1..=max_rings {
            let mut best: Option<(i32, i32, i32)> = None;
            for dz in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dz.abs()) != ring {
                        continue;
                    }
                    if !domain.allows(self, (cx + dx) as f32, (cz + dz) as f32) {
                        continue;
                    }
                    let d = dx * dx + dz * dz;
                    if best.is_none_or(|(best_d, ..)| d < best_d) {
                        best = Some((d, cx + dx, cz + dz));
                    }
                }
            }
            if let Some((_, tx, tz)) = best {
                return Some((tx as f32, tz as f32));
            }
        }
        None
    }

    /// Player start positions, in player order.
    pub fn starts(&self) -> &[(f32, f32)] {
        &self.starts
    }

    /// Whether the starts are to be about as good as each other
    /// ([`SkirmishSetup::fair_starts`]): then what is put on the map is
    /// shared out among them, too.
    pub fn has_fair_starts(&self) -> bool {
        self.fair
    }

    /// Stable fingerprint of the whole map, biomes included, for state
    /// hashing.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// Stable fingerprint of the land, water and starts, without the
    /// biomes. Anything generated from the map that matters to play (where
    /// resources go) is seeded from this, so the climate can't move it.
    pub fn terrain_digest(&self) -> u64 {
        self.terrain_digest
    }

    /// The map's separate stretches of dry land: which one each land tile
    /// is on.
    pub fn land_regions(&self) -> LandRegions {
        self.regions(Terrain::Land)
    }

    /// The same for water: which sea, lake or river each water tile is on,
    /// or `None` for one on a pond. There is nowhere to sail to on that.
    pub fn water_regions(&self) -> LandRegions {
        let mut waters = self.regions(Terrain::Water);
        let sizes = waters.sizes();
        for region in waters.regions.iter_mut().filter(|region| **region != 0) {
            if sizes[*region as usize - 1] < POND {
                *region = 0;
            }
        }
        waters
    }

    fn regions(&self, terrain: Terrain) -> LandRegions {
        let mut regions = vec![0u32; self.tiles.len()];
        let mut count = 0;
        for start in 0..self.tiles.len() {
            if regions[start] != 0 || self.tiles[start] != terrain {
                continue;
            }
            count += 1;
            regions[start] = count;
            let mut stack = vec![start];
            while let Some(i) = stack.pop() {
                let (row, col) = (i / self.side, i % self.side);
                // The tiles beside it, along its sides (none off the map).
                let neighbours = [
                    (row > 0).then(|| i - self.side),
                    (row + 1 < self.side).then(|| i + self.side),
                    (col > 0).then(|| i - 1),
                    (col + 1 < self.side).then(|| i + 1),
                ];
                for j in neighbours.into_iter().flatten() {
                    if regions[j] == 0 && self.tiles[j] == terrain {
                        regions[j] = count;
                        stack.push(j);
                    }
                }
            }
        }
        LandRegions {
            half: self.half,
            side: self.side,
            regions,
            count,
        }
    }
}

/// Water of fewer tiles than this is a pond.
const POND: usize = 1000;

/// Which stretch of dry land each land tile is on. Two land tiles are in the
/// same region when a walk over land, from tile to tile across their sides,
/// links them. (Tiles touching only at a corner don't count: a unit may not
/// be able to squeeze between them.)
#[derive(Debug, Clone)]
pub struct LandRegions {
    half: i32,
    side: usize,
    /// Per tile, row-major like the map's: 0 for water, otherwise the
    /// region, numbered from 1 in the order their first tiles come.
    regions: Vec<u32>,
    count: u32,
}

impl LandRegions {
    /// The region of the tile under grid position (x, z), or `None` on
    /// water or off the map.
    pub fn at(&self, x: f32, z: f32) -> Option<u32> {
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let (tx, tz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        let half = self.half.unsigned_abs();
        if tx.unsigned_abs() > half || tz.unsigned_abs() > half {
            return None;
        }
        let i = (tz + self.half) as usize * self.side + (tx + self.half) as usize;
        Some(self.regions[i]).filter(|&region| region != 0)
    }

    /// How many tiles each region has, region 1 first.
    pub fn sizes(&self) -> Vec<usize> {
        let mut sizes = vec![0; self.count as usize];
        for &region in self.regions.iter().filter(|&&r| r != 0) {
            sizes[region as usize - 1] += 1;
        }
        sizes
    }
}

fn open_starts(half: i32, players: usize) -> Vec<(f32, f32)> {
    // The centre, then points half way to the edge around it.
    const SLOTS: [(f32, f32); MAX_STARTS] = [
        (0.0, 0.0),
        (1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
    ];
    let far = (half as f32 * 0.5).floor();
    SLOTS
        .iter()
        .take(players)
        .map(|(x, z)| (x * far, z * far))
        .collect()
}

/// SplitMix64: small, fast, and identical everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// How many sets of starts are drawn to find a fair one.
const DRAWS: usize = 32;

/// Of several sets of starts, the one that treats everyone most alike.
fn fairest<T>(mut draw: impl FnMut() -> T, starts: impl Fn(&T) -> &[(f32, f32)]) -> T {
    (0..DRAWS)
        .map(|_| draw())
        .min_by(|a, b| unfairness(starts(a)).total_cmp(&unfairness(starts(b))))
        .expect("several were drawn")
}

/// How far a set of starts is from fair. Matches of equal opponents showed what
/// decides who does well: most of all how far everyone else is, all of them
/// together. So this is how much farther the best placed has it than the worst,
/// as a share of the usual distance. It also hurts to be the nearest rival of
/// several, who then all come to the same place. Two are always even.
fn unfairness(starts: &[(f32, f32)]) -> f32 {
    let (mut least, mut most, mut sum) = (f32::MAX, 0f32, 0.0);
    let mut sought = vec![0; starts.len()];
    for (i, a) in starts.iter().enumerate() {
        let (mut far, mut nearest) = (0.0, (f32::MAX, i));
        for (j, b) in starts.iter().enumerate().filter(|&(j, _)| j != i) {
            let distance = crate::distance(a.0, a.1, b.0, b.1);
            far += distance;
            if distance < nearest.0 {
                nearest = (distance, j);
            }
        }
        (least, most, sum) = (least.min(far), most.max(far), sum + far);
        sought[nearest.1] += 1;
    }
    let same_target = sought.into_iter().max().unwrap_or(1) as f32;
    (most - least) * starts.len() as f32 / sum + SOUGHT * (same_target - 1.0)
}

/// What each one more who has the same nearest rival counts, as a share of
/// the usual distance.
const SOUGHT: f32 = 0.1;

/// Deal the starts out by the seed. The generator finds them one after
/// another, and it shows: on the islands map the first is the one in the
/// middle, elsewhere the last is squeezed in between the others. In that
/// order player 1, who is the human in a match against the computer, would
/// have the same lot in every match.
fn deal(seed: u64, starts: &mut [(f32, f32)]) {
    let mut rng = Rng(seed ^ 0x6465_616c);
    for last in (1..starts.len()).rev() {
        starts.swap(last, (rng.next() % (last as u64 + 1)) as usize);
    }
}

struct Continent {
    x: f32,
    z: f32,
    radius: f32,
    coast: Option<coasts::Island>,
}

/// Where the islands of an islands map are and who starts where on them,
/// before there are coasts.
struct Archipelago {
    islands: Vec<Continent>,
    noise_seed: u32,
    starts: Vec<(f32, f32)>,
}

/// One island per player, spread over the map, each player starting at the
/// centre of their own.
fn islands(
    seed: u64,
    half: i32,
    players: usize,
    fair: bool,
    legacy: bool,
) -> (Vec<Terrain>, Vec<(f32, f32)>) {
    let mut rng = Rng(seed ^ 0x6d61_7067_656e);
    let h = half as f32;
    let count = players.max(MIN_STARTS);
    let mut draw = |first| archipelago(&mut rng, h, count, first, legacy);
    let Archipelago {
        islands,
        noise_seed,
        starts,
    } = if fair {
        // The best place for the first island is the middle, with all the
        // others round it: put it anywhere instead.
        fairest(|| draw(1), |drawn| &drawn.starts)
    } else {
        draw(CANDIDATES)
    };

    let side = (half * 2 + 1) as usize;
    let mut tiles = vec![Terrain::Water; side * side];
    for row in 0..side {
        let z = row as f32 - h;
        for col in 0..side {
            let x = col as f32 - h;
            tiles[row * side + col] = continent_tile(&islands, &starts, x, z, h, noise_seed);
        }
    }
    (tiles, starts)
}

/// Random spots tried for each island.
const CANDIDATES: usize = 24;

/// `count` islands, the first at the best of `first` random spots, and a
/// start on each.
fn archipelago(rng: &mut Rng, h: f32, count: usize, first: usize, legacy: bool) -> Archipelago {
    // Fewer islands are bigger: about the same land in all.
    let size = (0.78 / (count as f32).sqrt()).clamp(0.22, 0.5);
    // Centres stay where the start's cleared land misses the edge ocean.
    let reach = h - EDGE_OCEAN - START_CLEARANCE - 8.0;

    // Best-candidate sampling: each centre is the one of a handful of random
    // candidates farthest from those already placed (and from the edge), so
    // islands spread evenly whatever their number.
    let mut placed: Vec<Continent> = Vec::with_capacity(count);
    while placed.len() < count {
        let mut best: Option<(f32, f32, f32)> = None;
        let candidates = if placed.is_empty() { first } else { CANDIDATES };
        for _ in 0..candidates {
            let x = rng.range(-reach, reach).floor();
            let z = rng.range(-reach, reach).floor();
            let from_edge = (h - x.abs()).min(h - z.abs()) * 1.6;
            let room = placed
                .iter()
                .map(|c| {
                    let (dx, dz) = (c.x - x, c.z - z);
                    (dx * dx + dz * dz).sqrt()
                })
                .fold(from_edge, f32::min);
            if best.is_none_or(|(most, ..)| room > most) {
                best = Some((room, x, z));
            }
        }
        let (_, x, z) = best.expect("candidates were drawn");
        placed.push(Continent {
            x,
            z,
            radius: h * size * rng.range(0.92, 1.08),
            coast: None,
        });
    }
    let noise_seed = rng.next() as u32;

    if !legacy {
        let mut coast = Rng(u64::from(noise_seed) ^ 0x6973_6c61_6e64);
        for island in &mut placed {
            island.coast = Some(coasts::Island::new(&mut coast));
        }
    }

    // Each player somewhere on their island, a little way in from its
    // shore in some direction, never right by it.
    let land = |x: f32, z: f32| continent_tile(&placed, &[], x, z, h, noise_seed) == Terrain::Land;
    let mut starts: Vec<(f32, f32)> = Vec::with_capacity(placed.len());
    for island in &placed {
        let wander = island.radius * 0.45;
        let start = random_start(
            rng,
            (island.x, island.z),
            &starts,
            &land,
            |rng| {
                let from = (
                    island.x + rng.range(-wander, wander) * 0.5,
                    island.z + rng.range(-wander, wander) * 0.5,
                );
                let direction = (rng.next() % COMPASS.len() as u64) as usize;
                back_from_shore(rng, &land, from, direction, island.radius * 2.0)
            },
            |rng| {
                (
                    island.x + rng.range(-wander, wander),
                    island.z + rng.range(-wander, wander),
                )
            },
        );
        starts.push(start);
    }
    Archipelago {
        islands: placed,
        noise_seed,
        starts,
    }
}

/// Which way a two-land map is split, as the player sees it. The camera
/// looks along the grid diagonal, so screen east is grid (+x, -z) and screen
/// north is grid (+x, +z); the map itself is a diamond on screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Split {
    /// West and east lands; the channel runs up the screen.
    EastWest,
    /// South and north lands; the channel runs across the screen.
    NorthSouth,
}

impl Split {
    /// Grid (x, z) to (across the channel, along it), in tiles.
    fn rotate(self, x: f32, z: f32) -> (f32, f32) {
        let (east, north) = ((x - z) * FRAC_1_SQRT_2, (x + z) * FRAC_1_SQRT_2);
        match self {
            Split::EastWest => (east, north),
            Split::NorthSouth => (north, east),
        }
    }

    /// Inverse of [`Self::rotate`].
    fn unrotate(self, across: f32, along: f32) -> (f32, f32) {
        let (east, north) = match self {
            Split::EastWest => (across, along),
            Split::NorthSouth => (along, across),
        };
        (
            (east + north) * FRAC_1_SQRT_2,
            (north - east) * FRAC_1_SQRT_2,
        )
    }
}

/// 1/√2, written out so no platform's square root can differ.
const FRAC_1_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Two great lands split by a wide, meandering channel through the middle
/// of the map, with ocean around the edge. Players alternate sides (player 1
/// west, or south), each side's players spread evenly along it.
fn split(
    seed: u64,
    half: i32,
    players: usize,
    split: Split,
    legacy: bool,
) -> (Vec<Terrain>, Vec<(f32, f32)>) {
    let mut rng = Rng(seed ^ 0x73_706c_6974);
    let h = half as f32;
    let noise_seed = rng.next() as u32;

    let channel = (!legacy).then(|| coasts::Strait::new(noise_seed));

    // Each land is half the diamond: a triangle whose tip is a corner of the
    // map. Starts sit a third of the way out (near its middle), spread along
    // it where it is still wide.
    let corner = h / FRAC_1_SQRT_2; // centre to corner, rotated
    let across = (corner / 3.0).floor();
    let along_reach = (corner - across) * 0.72;
    let on_side = |side: usize| (players + 1 - side) / 2; // side 0 gets the odd one
    let land = |x: f32, z: f32| {
        split_tile(
            &[],
            x,
            z,
            split.rotate(x, z),
            h,
            noise_seed,
            channel.as_ref(),
        ) == Terrain::Land
    };
    let mut starts = Vec::with_capacity(players);
    let mut placed_on = [0usize; 2];
    for player in 0..players {
        let side = player % 2;
        let count = on_side(side) as f32;
        let index = placed_on[side] as f32;
        placed_on[side] += 1;
        // Its share of the side, and the middle of it.
        let slot = 2.0 * along_reach / count;
        let along = (-1.0 + (2.0 * index + 1.0) / count) * along_reach;
        let across = if side == 0 { -across } else { across };
        let (x, z) = split.unrotate(across, along);
        let middle = (x.floor(), z.floor());
        // Somewhere along its share, a little way back from the channel's
        // shore (or, failing that, anywhere in the middle of its share).
        let toward_channel = {
            let (x0, z0) = split.unrotate(0.0, 0.0);
            let (x1, z1) = split.unrotate(if side == 0 { 1.0 } else { -1.0 }, 0.0);
            // The across axis is a grid diagonal: one of the compass points.
            let (dx, dz) = (x1 - x0, z1 - z0);
            COMPASS
                .iter()
                .position(|&(cx, cz)| (cx - dx).abs() < 0.01 && (cz - dz).abs() < 0.01)
                .unwrap_or(0)
        };
        let start = random_start(
            &mut rng,
            middle,
            &starts,
            &land,
            |rng| {
                let from = split.unrotate(
                    across + rng.range(-0.25, 0.25) * across.abs(),
                    along + rng.range(-0.35, 0.35) * slot,
                );
                back_from_shore(rng, &land, from, toward_channel, corner)
            },
            |rng| {
                split.unrotate(
                    across + rng.range(-0.25, 0.25) * across.abs(),
                    along + rng.range(-0.35, 0.35) * slot,
                )
            },
        );
        starts.push(start);
    }

    let side = (half * 2 + 1) as usize;
    let mut tiles = vec![Terrain::Water; side * side];
    for row in 0..side {
        let z = row as f32 - h;
        for col in 0..side {
            let x = col as f32 - h;
            tiles[row * side + col] = split_tile(
                &starts,
                x,
                z,
                split.rotate(x, z),
                h,
                noise_seed,
                channel.as_ref(),
            );
        }
    }
    (tiles, starts)
}

/// Half the width of a split map's channel, before it wanders, in tiles.
const CHANNEL_HALF_WIDTH: f32 = 34.0;
/// How far a split map's channel swings off the centre line, in tiles.
const CHANNEL_MEANDER: f32 = 40.0;

fn split_tile(
    starts: &[(f32, f32)],
    x: f32,
    z: f32,
    (across, along): (f32, f32),
    h: f32,
    seed: u32,
    channel: Option<&coasts::Strait>,
) -> Terrain {
    for (sx, sz) in starts {
        let (dx, dz) = (x - sx, z - sz);
        if dx * dx + dz * dz <= START_CLEARANCE * START_CLEARANCE {
            return Terrain::Land;
        }
    }
    // The channel's centre wanders with distance along it, and its width
    // breathes between straits and open water.
    let (centre, width) = match channel {
        Some(strait) => strait.section(along, h),
        None => (
            CHANNEL_MEANDER * (fbm(along / 150.0, 0.5, seed ^ 0x11) * 2.0 - 1.0),
            CHANNEL_HALF_WIDTH + 20.0 * (fbm(along / 60.0, 3.5, seed ^ 0x22) - 0.5),
        ),
    };
    // Ragged coasts, on the channel and on the open sea.
    let roughness = if channel.is_some() { 18.0 } else { 7.0 };
    let coast = roughness * (fbm(x / 26.0, z / 26.0, seed ^ 0x33) - 0.5);
    if (across - centre).abs() <= width + coast {
        return Terrain::Water;
    }
    // Wide bays bite into the outer coast.
    let edge = (h - x.abs()).min(h - z.abs());
    let reach = if channel.is_some() { 122.0 } else { 90.0 };
    let bays = reach * (fbm(x / 80.0, z / 80.0, seed ^ 0x9e37) - 0.45).max(0.0);
    if edge <= EDGE_OCEAN + bays + coast {
        return Terrain::Water;
    }
    // Only old matches have inland ponds that can strand a fleet.
    if channel.is_none() && fbm(x / 50.0, z / 50.0, seed ^ 0x44) > 0.73 {
        return Terrain::Water;
    }
    Terrain::Land
}

fn continent_tile(
    continents: &[Continent],
    starts: &[(f32, f32)],
    x: f32,
    z: f32,
    h: f32,
    seed: u32,
) -> Terrain {
    for (sx, sz) in starts {
        let (dx, dz) = (x - sx, z - sz);
        if dx * dx + dz * dz <= START_CLEARANCE * START_CLEARANCE {
            return Terrain::Land;
        }
    }

    // Warp the plane before measuring distances, so continents come out as
    // irregular blobs and the straits between them bend.
    let warp = if continents[0].coast.is_some() {
        h * 0.12
    } else {
        38.0
    };
    let wx = x + warp * (fbm(x / 110.0, z / 110.0, seed ^ 0x51) * 2.0 - 1.0);
    let wz = z + warp * (fbm(x / 110.0, z / 110.0, seed ^ 0xa7) * 2.0 - 1.0);

    // Nearest and second-nearest continent, by distance relative to size.
    let (mut d1, mut d2) = (f32::MAX, f32::MAX);
    let mut nearest = 0;
    for (i, c) in continents.iter().enumerate() {
        let (dx, dz) = (wx - c.x, wz - c.z);
        let d = (dx * dx + dz * dz).sqrt() / c.radius;
        if d < d1 {
            d2 = d1;
            d1 = d;
            nearest = i;
        } else if d < d2 {
            d2 = d;
        }
    }

    let island = &continents[nearest];
    let radius = island.radius;
    // Ragged coastlines: fractal noise pushes the shore in and out.
    let wobble = fbm(x / 46.0, z / 46.0, seed) * 2.0 - 1.0;
    let land = match &island.coast {
        Some(coast) => {
            coast.radius((wx - island.x) / radius, (wz - island.z) / radius) - d1 + 0.33 * wobble
        }
        None => 1.0 - d1 + 0.42 * wobble,
    };
    // Keep a sea lane where two continents would otherwise meet. Its width
    // wanders between narrow straits and open sounds.
    let gap = (d2 - d1) * radius;
    let lane = CHANNEL + 22.0 * fbm(x / 60.0, z / 60.0, seed ^ 0x3c);
    // And open ocean along the map edge.
    let edge = (h - x.abs()).min(h - z.abs());
    let edge_wobble = 6.0 * (fbm(x / 20.0, z / 20.0, seed ^ 0x9e37) - 0.5);

    if land > 0.0 && gap > lane && edge > EDGE_OCEAN + edge_wobble {
        Terrain::Land
    } else {
        Terrain::Water
    }
}

/// Directions a map's climate may warm toward: the grid axes and the
/// diagonals, as whole steps so no trigonometry is needed.
const WARMWARD: [(f32, f32); 8] = [
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    (-1.0, 1.0),
    (-1.0, 0.0),
    (-1.0, -1.0),
    (0.0, -1.0),
    (1.0, -1.0),
];
/// Temperatures below this are winter.
const COLD: f32 = -0.25;
/// Temperatures above this are desert. Between the two is temperate, so a
/// smooth temperature never puts winter beside desert.
const HOT: f32 = 0.25;
/// How much warmer than the middle the warm edge of the map is, at least
/// and at most.
const SLOPE: (f32, f32) = (0.1, 1.0);
/// How far the whole map may be warmer or colder than usual.
const BIAS: f32 = 0.4;
/// How much the broad swells and dips move the temperature, either way.
const SWELL: f32 = 0.25;
/// Swells per half the map's width: each about a third of the map across.
const SWELL_FREQ: f32 = 1.3;
/// Islands sample the climate at only a few points, their middles, so it
/// varies this much more steeply across an islands map, or most islands
/// would share a biome.
const ISLAND_CONTRAST: f32 = 1.6;
/// A patch of one biome smaller than one of this many parts of the map,
/// wholly surrounded by another, takes the biome around it.
const SMALLEST_PATCH: usize = 40;

/// A map's climate, chosen from its seed: warmer toward one side (or
/// corner), with very broad swells and dips on top.
struct Climate {
    /// Grid direction the temperature rises toward.
    toward: (f32, f32),
    /// Temperature at the warm edge, above the middle.
    slope: f32,
    /// Temperature at the middle of the map.
    bias: f32,
    /// How strongly the slope and swells count.
    contrast: f32,
    noise_seed: u32,
    half: f32,
}

impl Climate {
    fn new(seed: u64, half: i32, contrast: f32) -> Self {
        let mut rng = Rng(seed ^ 0x636c_696d_6174);
        Self {
            toward: WARMWARD[(rng.next() % WARMWARD.len() as u64) as usize],
            slope: rng.range(SLOPE.0, SLOPE.1),
            bias: rng.range(-BIAS, BIAS),
            contrast,
            noise_seed: rng.next() as u32,
            half: half.max(1) as f32,
        }
    }

    /// Temperature at grid position (x, z): around -1 (bitter) to 1 (hot).
    fn temperature(&self, x: f32, z: f32) -> f32 {
        // Measured across the map, -1 edge to 1 edge, so the climate is as
        // broad on a small map as on a big one.
        let (u, v) = (x / self.half, z / self.half);
        let (dx, dz) = self.toward;
        let along = (dx * u + dz * v) / (dx.abs() + dz.abs());
        let (fu, fv) = (u * SWELL_FREQ, v * SWELL_FREQ);
        let swell = 0.7 * value_noise(fu, fv, self.noise_seed)
            + 0.3 * value_noise(fu * 2.0, fv * 2.0, self.noise_seed ^ 0x5bd1);
        self.bias + self.contrast * (self.slope * along + SWELL * (swell * 2.0 - 1.0))
    }

    fn biome(&self, x: f32, z: f32) -> Biome {
        band(self.temperature(x, z))
    }
}

/// The biome of a temperature.
fn band(t: f32) -> Biome {
    if t < COLD {
        Biome::Winter
    } else if t > HOT {
        Biome::Desert
    } else {
        Biome::Temperate
    }
}

/// Every tile's biome. Most maps band a smooth temperature into winter,
/// temperate and desert. On an islands map each island takes the climate at
/// its middle instead, and the sea that of the nearest land. Small enclosed
/// patches then take the biome around them, and a last pass makes sure
/// winter never touches desert.
fn biomes(map: &GameMap, seed: u64) -> Vec<Biome> {
    let contrast = match map.kind {
        MapKind::Islands => ISLAND_CONTRAST,
        _ => 1.0,
    };
    let climate = Climate::new(seed, map.half, contrast);
    let (side, half) = (map.side, map.half);
    let field = || -> Vec<Biome> {
        (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as i32 - half, (i / side) as i32 - half);
                climate.biome(x as f32, z as f32)
            })
            .collect()
    };
    let mut biomes = match map.kind {
        MapKind::Islands => island_biomes(map, &climate).unwrap_or_else(field),
        _ => field(),
    };
    let smallest = side * side / SMALLEST_PATCH;
    for _ in 0..3 {
        if !absorb_enclaves(&mut biomes, side, smallest) {
            break;
        }
    }
    part_winter_from_desert(&mut biomes, side);
    biomes
}

/// Each land mass in the climate at its middle, and each stretch of sea in
/// that of the land nearest it, so an island is all one biome and the sea
/// between two islands changes halfway across. Two islands whose seas meet
/// are never winter and desert. `None` on a map without land.
fn island_biomes(map: &GameMap, climate: &Climate) -> Option<Vec<Biome>> {
    let regions = map.land_regions();
    let count = regions.count as usize;
    if count == 0 {
        return None;
    }
    let (side, half) = (map.side, map.half as i64);

    // The middle of each land mass, from whole-tile sums.
    let mut sums = vec![(0i64, 0i64, 0i64); count];
    for (i, &region) in regions.regions.iter().enumerate() {
        if region != 0 {
            let sum = &mut sums[region as usize - 1];
            sum.0 += (i % side) as i64 - half;
            sum.1 += (i / side) as i64 - half;
            sum.2 += 1;
        }
    }
    let temperature: Vec<f32> = sums
        .iter()
        .map(|&(x, z, n)| climate.temperature(x as f32 / n as f32, z as f32 / n as f32))
        .collect();
    let mut biome: Vec<Biome> = temperature.iter().map(|&t| band(t)).collect();

    // The sea belongs to the nearest land as the crow flies, so where two
    // islands' seas meet follows their coasts.
    let nearest = nearest_land(&regions.regions, side);
    let owner: Vec<u32> = nearest.iter().map(|&i| regions.regions[i]).collect();

    // Lands whose stretches meet, even at a corner.
    let mut meeting = std::collections::BTreeSet::new();
    for i in 0..owner.len() {
        for j in around(i, side) {
            if owner[i] != owner[j] {
                meeting.insert((owner[i].min(owner[j]), owner[i].max(owner[j])));
            }
        }
    }
    // Winter beside desert: the one nearer temperate gives way, until no
    // such pair is left. Each round turns one land temperate.
    let clashing = |a: Biome, b: Biome| {
        matches!(
            (a, b),
            (Biome::Winter, Biome::Desert) | (Biome::Desert, Biome::Winter)
        )
    };
    let margin = |biome: Biome, t: f32| match biome {
        Biome::Winter => COLD - t,
        Biome::Desert => t - HOT,
        Biome::Temperate => 0.0,
    };
    while let Some(&(a, b)) = meeting
        .iter()
        .find(|&&(a, b)| clashing(biome[a as usize - 1], biome[b as usize - 1]))
    {
        let (a, b) = (a as usize - 1, b as usize - 1);
        let softer = if margin(biome[a], temperature[a]) <= margin(biome[b], temperature[b]) {
            a
        } else {
            b
        };
        biome[softer] = Biome::Temperate;
    }
    Some(
        owner
            .iter()
            .map(|&region| biome[region as usize - 1])
            .collect(),
    )
}

/// For every tile, the nearest tile of land (`regions` non-zero) in a
/// straight line: land tiles are their own. Two sweeps over the map, down
/// and then up, each hand a tile's nearest land on to its neighbours
/// (8SSEDT), which is exact or within a fraction of a tile. Distances are
/// whole-tile squares, and ties keep the land found first, so the result is
/// the same everywhere. `regions` must have some land.
fn nearest_land(regions: &[u32], side: usize) -> Vec<usize> {
    let mut nearest: Vec<Option<usize>> = (0..regions.len())
        .map(|i| (regions[i] != 0).then_some(i))
        .collect();
    let far = |i: usize, site: Option<usize>| -> i64 {
        site.map_or(i64::MAX, |site| {
            let dx = (i % side) as i64 - (site % side) as i64;
            let dz = (i / side) as i64 - (site / side) as i64;
            dx * dx + dz * dz
        })
    };
    // Offer tile (row, col) the nearest land of its neighbour at (dr, dc).
    let mut offer = |row: usize, col: usize, (dr, dc): (i64, i64)| {
        let (r, c) = (row as i64 + dr, col as i64 + dc);
        if r < 0 || c < 0 || r >= side as i64 || c >= side as i64 {
            return;
        }
        let (i, j) = (row * side + col, r as usize * side + c as usize);
        if far(i, nearest[j]) < far(i, nearest[i]) {
            nearest[i] = nearest[j];
        }
    };
    for row in 0..side {
        for col in 0..side {
            for step in [(0, -1), (-1, -1), (-1, 0), (-1, 1)] {
                offer(row, col, step);
            }
        }
        for col in (0..side).rev() {
            offer(row, col, (0, 1));
        }
    }
    for row in (0..side).rev() {
        for col in (0..side).rev() {
            for step in [(0, 1), (1, 1), (1, 0), (1, -1)] {
                offer(row, col, step);
            }
        }
        for col in 0..side {
            offer(row, col, (0, -1));
        }
    }
    nearest
        .into_iter()
        .map(|site| site.expect("some land reaches every tile"))
        .collect()
}

/// Give each patch of one biome smaller than `smallest` tiles, wholly
/// surrounded by a single other biome, to the biome around it. Returns
/// whether anything changed.
fn absorb_enclaves(biomes: &mut [Biome], side: usize, smallest: usize) -> bool {
    let mut seen = vec![false; biomes.len()];
    let mut patch = Vec::new();
    let mut changed = false;
    for start in 0..biomes.len() {
        if seen[start] {
            continue;
        }
        let biome = biomes[start];
        seen[start] = true;
        patch.clear();
        patch.push(start);
        let mut bordering = [false; 3];
        let mut next = 0;
        while next < patch.len() {
            let i = patch[next];
            next += 1;
            for j in beside(i, side) {
                if biomes[j] != biome {
                    bordering[biomes[j] as usize] = true;
                } else if !seen[j] {
                    seen[j] = true;
                    patch.push(j);
                }
            }
        }
        let mut others = Biome::ALL.into_iter().filter(|b| bordering[*b as usize]);
        if let (true, Some(around), None) = (patch.len() < smallest, others.next(), others.next()) {
            for &i in &patch {
                biomes[i] = around;
            }
            changed = true;
        }
    }
    changed
}

/// The last word on winter never touching desert: any desert tile beside a
/// winter one, along a side or at a corner, turns temperate. The climate
/// already keeps them apart, so this seldom finds anything.
fn part_winter_from_desert(biomes: &mut [Biome], side: usize) {
    let thaw: Vec<usize> = (0..biomes.len())
        .filter(|&i| {
            biomes[i] == Biome::Desert && around(i, side).any(|j| biomes[j] == Biome::Winter)
        })
        .collect();
    for i in thaw {
        biomes[i] = Biome::Temperate;
    }
}

/// The tiles beside tile `i` along its sides, on a square map `side` tiles
/// across (row-major).
fn beside(i: usize, side: usize) -> impl Iterator<Item = usize> {
    let (row, col) = (i / side, i % side);
    [
        (row > 0).then(|| i - side),
        (row + 1 < side).then(|| i + side),
        (col > 0).then(|| i - 1),
        (col + 1 < side).then(|| i + 1),
    ]
    .into_iter()
    .flatten()
}

/// The up to eight tiles around tile `i`, at its sides and corners.
fn around(i: usize, side: usize) -> impl Iterator<Item = usize> {
    let (row, col) = ((i / side) as i64, (i % side) as i64);
    let side = side as i64;
    (-1..=1)
        .flat_map(move |dr| (-1..=1).map(move |dc| (row + dr, col + dc)))
        .filter(move |&(r, c)| {
            (r, c) != (row, col) && (0..side).contains(&r) && (0..side).contains(&c)
        })
        .map(move |(r, c)| (r * side + c) as usize)
}

/// Four octaves of value noise, in [0, 1].
fn fbm(x: f32, z: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for octave in 0..4u32 {
        sum += amp * value_noise(x * freq, z * freq, seed.wrapping_add(octave * 0x9e37));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let (x0, z0) = (x.floor(), z.floor());
    let (tx, tz) = (smooth(x - x0), smooth(z - z0));
    let (ix, iz) = (x0 as i32, z0 as i32);
    let a = lattice(ix, iz, seed);
    let b = lattice(ix + 1, iz, seed);
    let c = lattice(ix, iz + 1, seed);
    let d = lattice(ix + 1, iz + 1, seed);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    top + (bottom - top) * tz
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lattice(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (z as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: i32 = 256;
    const SEEDS: [u64; 4] = [1, 99, 2024, 12345];

    /// Each of `seeds` for the maps of older matches, then for fair ones.
    fn old_and_fair(seeds: &[u64]) -> impl Iterator<Item = (u64, bool)> + '_ {
        seeds
            .iter()
            .flat_map(|&seed| [false, true].map(|fair| (seed, fair)))
    }

    fn waterside(kind: MapKind, seed: u64, players: usize, fair: bool) -> GameMap {
        GameMap::lay_out(kind, seed, HALF, players, Opening::Waterside, fair)
    }

    fn land_fraction(map: &GameMap) -> f32 {
        let land = map.tiles.iter().filter(|t| **t == Terrain::Land).count();
        land as f32 / map.tiles.len() as f32
    }

    /// Sizes of the land masses bigger than `min` tiles, largest first.
    fn land_masses(map: &GameMap, min: usize) -> Vec<usize> {
        let mut sizes: Vec<usize> = map
            .land_regions()
            .sizes()
            .into_iter()
            .filter(|&size| size >= min)
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes
    }

    /// A small map from rows of `#` (land) and `.` (water), top row first
    /// (highest z), each `2 * half + 1` long.
    fn sketch(rows: &[&str]) -> GameMap {
        let side = rows.len();
        let half = (side as i32 - 1) / 2;
        let mut tiles = vec![Terrain::Water; side * side];
        for (r, row) in rows.iter().enumerate() {
            let z = half - r as i32;
            for (c, ch) in row.chars().enumerate() {
                if ch == '#' {
                    tiles[(z + half) as usize * side + c] = Terrain::Land;
                }
            }
        }
        GameMap {
            kind: MapKind::Open,
            geography: Geography::Original,
            opening: Opening::Waterside,
            half,
            side,
            tiles,
            river: Vec::new(),
            downstream: original_downstream(),
            starts: Vec::new(),
            fair: false,
            biomes: vec![Biome::Temperate; side * side],
            terrain_digest: 0,
            digest: 0,
        }
    }

    #[test]
    fn land_regions_join_tiles_along_their_sides_only() {
        let map = sketch(&[
            "##...", //
            "##...", //
            "..#..", //
            "...##", //
            "...##",
        ]);
        let regions = map.land_regions();
        // Top left (x -2..-1, z 1..2), the middle tile, and the bottom right
        // touch only at corners: three regions.
        let top_left = regions.at(-2.0, 2.0).unwrap();
        let middle = regions.at(0.0, 0.0).unwrap();
        let bottom_right = regions.at(2.0, -2.0).unwrap();
        assert_eq!(regions.at(-1.0, 1.0), Some(top_left));
        assert_eq!(regions.at(1.4, -1.4), Some(bottom_right));
        assert_ne!(top_left, middle);
        assert_ne!(middle, bottom_right);
        assert_ne!(top_left, bottom_right);
        assert_eq!(regions.sizes().iter().sum::<usize>(), 9);
        // Water and off the map are no region.
        assert_eq!(regions.at(2.0, 2.0), None);
        assert_eq!(regions.at(9.0, 0.0), None);
        assert_eq!(regions.at(f32::NAN, 0.0), None);
    }

    #[test]
    fn each_sea_is_a_region_of_the_water_and_a_pond_is_none() {
        // Two seas with a strip of land between them, which a pond is on.
        let side = 2 * 40 + 1;
        let (sea, land) = (".".repeat(side), "#".repeat(side));
        let pond = format!("{}{}{}", "#".repeat(30), ".".repeat(21), "#".repeat(30));
        let mut rows = vec![sea.as_str(); side];
        for (i, row) in rows.iter_mut().enumerate().skip(30).take(12) {
            *row = if (32..40).contains(&i) { &pond } else { &land };
        }
        let waters = sketch(&rows).water_regions();
        let (north, south) = (waters.at(0.0, 40.0), waters.at(0.0, -40.0));
        assert!(north.is_some() && south.is_some());
        assert_ne!(north, south);
        assert_eq!(waters.at(-40.0, 38.0), north);
        assert_eq!(waters.at(0.0, 5.0), None, "a pond");
        assert_eq!(waters.at(-40.0, 5.0), None, "land");
    }

    #[test]
    fn each_island_start_is_its_own_region() {
        let open = GameMap::generate_for_players(MapKind::Open, 1, 64, 2);
        assert_eq!(open.land_regions().sizes().len(), 1);
        let islands = GameMap::generate_for_players(MapKind::Islands, 1, HALF, 3);
        let regions = islands.land_regions();
        let starts: Vec<u32> = islands
            .starts()
            .iter()
            .map(|&(x, z)| regions.at(x, z).expect("starts are on land"))
            .collect();
        assert_eq!(starts.len(), 3);
        assert!(starts[0] != starts[1] && starts[1] != starts[2] && starts[0] != starts[2]);
    }

    fn water_between(map: &GameMap, (ax, az): (f32, f32), (bx, bz): (f32, f32)) -> bool {
        (0..=400).any(|i| {
            let t = i as f32 / 400.0;
            !map.is_land(ax + (bx - ax) * t, az + (bz - az) * t)
        })
    }

    #[test]
    fn same_seed_same_map() {
        for kind in MapKind::CHOICES {
            let a = GameMap::generate(kind, 7, HALF);
            let b = GameMap::generate(kind, 7, HALF);
            assert_eq!(a.digest(), b.digest());
            let c = GameMap::generate(kind, 8, HALF);
            assert_ne!(a.digest(), c.digest(), "{kind:?}");
        }
    }

    #[test]
    fn every_map_has_land_and_sea() {
        for kind in MapKind::CHOICES {
            for players in [2, MAX_STARTS] {
                for (seed, fair) in old_and_fair(&SEEDS) {
                    let map = waterside(kind, seed, players, fair);
                    let land = land_fraction(&map);
                    assert!(
                        if kind == MapKind::InlandSea {
                            (0.65..0.90).contains(&land)
                        } else {
                            (0.25..0.8).contains(&land)
                        },
                        "{kind:?}, {players} players, seed {seed}, fair {fair}: land {land}"
                    );
                }
            }
        }
    }

    #[test]
    fn islands_maps_have_an_island_per_empire() {
        for players in 2..=MAX_STARTS {
            for (seed, fair) in old_and_fair(&SEEDS) {
                let map = waterside(MapKind::Islands, seed, players, fair);
                // Big islands, not the odd rock off a coast.
                let islands = land_masses(&map, 2_000);
                assert_eq!(
                    islands.len(),
                    players,
                    "seed {seed}, fair {fair}, {players} players: {islands:?}"
                );
                // Everyone starts on their own.
                let starts = map.starts();
                for (i, a) in starts.iter().enumerate() {
                    for b in &starts[..i] {
                        assert!(
                            water_between(&map, *a, *b),
                            "seed {seed}, fair {fair}, {players} players: {a:?} and {b:?} share land"
                        );
                    }
                }
            }
        }
        // Alone, there are still two: someone to face later.
        let solo = GameMap::generate_for_players(MapKind::Islands, 1, HALF, 1);
        assert_eq!(land_masses(&solo, 2_000).len(), 2);
    }

    #[test]
    fn split_maps_are_two_lands_with_players_on_alternate_sides() {
        for (kind, axis) in [(MapKind::EastWest, 0), (MapKind::NorthSouth, 1)] {
            for players in 2..=MAX_STARTS {
                for seed in SEEDS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    let lands = land_masses(&map, 2_000);
                    assert_eq!(lands.len(), 2, "{kind:?}, seed {seed}: {lands:?}");
                    // Two great lands of much the same size.
                    assert!(lands[1] * 10 >= lands[0] * 7, "{kind:?}: {lands:?}");
                    let starts = map.starts();
                    for (i, start) in starts.iter().enumerate() {
                        // Screen east is grid x - z; screen north, x + z.
                        let across = if axis == 0 {
                            start.0 - start.1
                        } else {
                            start.0 + start.1
                        };
                        assert_eq!(across < 0.0, i % 2 == 0, "{kind:?}: start {i} {start:?}");
                        for (j, other) in starts[..i].iter().enumerate() {
                            // Rivals across the channel have water between.
                            if j % 2 != i % 2 {
                                assert!(water_between(&map, *start, *other));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn two_player_maps_are_the_default_and_counts_clamp() {
        for kind in [
            MapKind::Islands,
            MapKind::EastWest,
            MapKind::NorthSouth,
            MapKind::Open,
        ] {
            let plain = GameMap::generate(kind, 12345, HALF);
            let two = GameMap::generate_for_players(kind, 12345, HALF, 2);
            assert_eq!(plain.digest(), two.digest());
            assert_eq!(
                GameMap::generate_for_players(kind, 12345, HALF, 0).digest(),
                plain.digest()
            );
            assert_eq!(
                GameMap::generate_for_players(kind, 12345, HALF, 99)
                    .starts()
                    .len(),
                MAX_STARTS
            );
        }
    }

    #[test]
    fn every_player_gets_a_start_with_room_around_it() {
        for kind in MapKind::CHOICES {
            for (seed, fair) in old_and_fair(&[1, 7, 99, 2024, 12345, 987_654_321]) {
                for players in 2..=MAX_STARTS {
                    let map = waterside(kind, seed, players, fair);
                    let starts = map.starts();
                    assert_eq!(starts.len(), players, "{kind:?}, seed {seed}, fair {fair}");
                    for (i, (x, z)) in starts.iter().enumerate() {
                        for (dx, dz) in [(0.0, 0.0), (11.0, 6.0), (-10.0, 6.0), (-10.0, -6.0)] {
                            assert!(
                                map.is_land(x + dx, z + dz),
                                "{kind:?}, seed {seed}, fair {fair}, {players} players: start {i} + ({dx}, {dz})"
                            );
                        }
                        for (ox, oz) in &starts[..i] {
                            let (dx, dz) = (x - ox, z - oz);
                            let apart = (dx * dx + dz * dz).sqrt();
                            assert!(
                                apart >= START_SPACING,
                                "{kind:?}, seed {seed}, fair {fair}, {players} players: start {i} is {apart} from another"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn starts_have_room_from_the_coast_and_the_map_edge() {
        for kind in MapKind::CHOICES {
            for (seed, fair) in old_and_fair(&[1, 7, 99, 2024, 12345, 987_654_321]) {
                for players in 2..=MAX_STARTS {
                    let map = waterside(kind, seed, players, fair);
                    for (i, &(x, z)) in map.starts().iter().enumerate() {
                        // Past the cleared ground, so this is the land as
                        // generated: no coast, lake or edge that near.
                        let reach = START_ROOM;
                        for (dx, dz) in COMPASS {
                            assert!(
                                map.is_land(x + dx * reach, z + dz * reach),
                                "{kind:?}, seed {seed}, fair {fair}, {players} players: start {i} at ({x}, {z})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_start_has_a_shore_within_reach_of_its_borders() {
        for kind in MapKind::CHOICES {
            for (seed, fair) in old_and_fair(&[1, 7, 99, 2024, 12345, 987_654_321]) {
                for players in 2..=MAX_STARTS {
                    let map = waterside(kind, seed, players, fair);
                    for (i, &(x, z)) in map.starts().iter().enumerate() {
                        let land = |x: f32, z: f32| map.is_land(x, z);
                        assert!(
                            coastal(&land, x, z),
                            "{kind:?}, seed {seed}, fair {fair}, {players} players: start {i} at ({x}, {z})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn domains_go_where_they_may() {
        let map = GameMap::generate(MapKind::Islands, 3, HALF);
        let (sx, sz) = map.starts()[0];
        let sea = map.nearest_for(Domain::Sea, sx, sz, 40).unwrap();
        assert!(!map.is_land(sea.0, sea.1));
        assert!(Domain::Sea.allows(&map, sea.0, sea.1));
        assert!(!Domain::Land.allows(&map, sea.0, sea.1));
        assert!(Domain::Amphibious.allows(&map, sea.0, sea.1));
        assert!(Domain::Amphibious.allows(&map, sx, sz));
        assert!(!Domain::Sea.allows(&map, sx, sz));
        // Off the map is nowhere.
        let off = HALF as f32 + 3.0;
        assert!(!Domain::Sea.allows(&map, off, 0.0));
        assert!(!Domain::Amphibious.allows(&map, off, 0.0));
    }

    #[test]
    fn fair_starts_are_about_as_good_as_each_other() {
        for kind in MapKind::CHOICES {
            // Two and two are even as they are on the maps with two lands, and
            // four and four not much worse.
            let lined_up = matches!(kind, MapKind::EastWest | MapKind::NorthSouth);
            let (players, better) = if lined_up { (8, 1.2) } else { (4, 2.0) };
            let usual = |fair| -> f32 {
                let maps = (0..6).map(|seed| waterside(kind, seed, players, fair));
                maps.map(|map| unfairness(map.starts())).sum()
            };
            let (old, fair) = (usual(false), usual(true));
            assert!(fair < old / better, "{kind:?}: {fair}, {old} before");
        }
        // Two pairs have the same lot. One in the middle is nearer to all the
        // others together, and the nearest rival of each of them.
        let pairs = [(0.0, 0.0), (0.0, 80.0), (90.0, 0.0), (90.0, 80.0)];
        assert!(unfairness(&pairs) < 1e-5);
        let round_one = [(45.0, 45.0), (0.0, 90.0), (90.0, 0.0), (90.0, 90.0)];
        assert!((unfairness(&round_one) - 0.561).abs() < 0.001);
    }

    #[test]
    fn the_first_island_is_no_longer_the_one_in_the_middle() {
        let from_the_middle = |fair| -> f32 {
            let firsts = (0..12).map(|seed| islands(seed, HALF, 4, fair, false).1[0]);
            firsts.map(|(x, z)| x.hypot(z)).sum()
        };
        let (old, fair) = (from_the_middle(false), from_the_middle(true));
        assert!(fair > 2.0 * old, "{fair}, {old} before");
    }

    #[test]
    fn nobody_has_the_same_place_in_every_match() {
        let mut dealt = [[0; 4]; 4];
        for seed in 0..60 {
            let mut starts = [0.0, 1.0, 2.0, 3.0].map(|place| (place, 0.0));
            deal(seed, &mut starts);
            for (seat, (place, _)) in starts.into_iter().enumerate() {
                dealt[seat][place as usize] += 1;
            }
        }
        let often = |n: &i32| (6..=27).contains(n);
        assert!(dealt.iter().flatten().all(often), "{dealt:?}");
        // Player 1 is west of the channel in some matches and east in others.
        let west = |seed| {
            let (x, z) = waterside(MapKind::EastWest, seed, 4, true).starts()[0];
            x < z
        };
        let seeds = (0..12).filter(|&seed| west(seed)).count();
        assert!((2..=10).contains(&seeds), "{seeds} of 12");
    }

    #[test]
    fn saved_fair_starts_keep_their_original_geography() {
        // From the last generator, after fair starts were introduced.
        let before = [
            (MapKind::Islands, 428948187966258065),
            (MapKind::EastWest, 14975714515472555997),
            (MapKind::NorthSouth, 16832139121978309262),
            (MapKind::Riverlands, 13236875854518242394),
            (MapKind::InlandSea, 2599382752271203572),
            (MapKind::TwinBays, 3540149326063686856),
        ];
        let mut setup: SkirmishSetup =
            ron::from_str("(ai_opponents: 3, fair_starts: true)").unwrap();
        for (map, digest) in before {
            setup.map = map;
            assert_eq!(
                GameMap::for_match(&setup, 12345, HALF).digest(),
                digest,
                "{map:?}"
            );
            let new = SkirmishSetup {
                map,
                opening: setup.opening,
                ai_opponents: 3,
                ..Default::default()
            };
            assert_ne!(
                GameMap::for_match(&new, 12345, HALF).digest(),
                digest,
                "{map:?}"
            );
        }
    }

    #[test]
    fn older_matches_keep_their_maps() {
        // As they came out before there were fair starts.
        let before = [
            (MapKind::Islands, 17787310850203992843, 11903397919144437726),
            (MapKind::EastWest, 10288608945276695263, 9525830408698614567),
            (
                MapKind::NorthSouth,
                16514645246799751080,
                13575222258907489543,
            ),
            (
                MapKind::Riverlands,
                14378461937503052565,
                14083716269577855939,
            ),
            (MapKind::InlandSea, 7190605843286641851, 584910064042551123),
            (MapKind::TwinBays, 5292609042734062679, 5382029014369108544),
        ];
        let old: SkirmishSetup = ron::from_str("(ai_opponents: 3)").unwrap();
        for (map, waterside, inland) in before {
            for (opening, digest) in [(Opening::Waterside, waterside), (Opening::Inland, inland)] {
                let setup = SkirmishSetup {
                    map,
                    opening,
                    ..old.clone()
                };
                let laid_out = GameMap::for_match(&setup, 12345, HALF);
                assert_eq!(laid_out.digest(), digest, "{map:?} {opening:?}");
            }
        }
        // The tutorial's open map stays as it is, with nothing dealt out.
        for seed in 1..5 {
            let [now, then] = [true, false].map(|fair| waterside(MapKind::Open, seed, 4, fair));
            assert_eq!(now.digest(), then.digest());
        }
    }

    #[test]
    fn starts_move_from_seed_to_seed() {
        for kind in MapKind::CHOICES {
            let firsts: std::collections::BTreeSet<(i32, i32)> = (0..8)
                .map(|seed| {
                    let map = GameMap::generate_for_players(kind, seed, HALF, 4);
                    let (x, z) = map.starts()[0];
                    (x as i32, z as i32)
                })
                .collect();
            assert!(firsts.len() >= 6, "{kind:?}: {firsts:?}");
        }
    }

    #[test]
    fn open_map_starts_are_spread_out() {
        let map = GameMap::generate_for_players(MapKind::Open, 1, HALF, MAX_STARTS);
        let starts = map.starts();
        assert_eq!(starts.len(), MAX_STARTS);
        for (i, a) in starts.iter().enumerate() {
            assert!(map.is_land(a.0, a.1));
            for b in &starts[..i] {
                let (dx, dz) = (a.0 - b.0, a.1 - b.1);
                assert!((dx * dx + dz * dz).sqrt() >= START_SPACING);
            }
        }
    }

    #[test]
    fn only_the_inland_sea_is_enclosed() {
        for kind in MapKind::CHOICES {
            for players in [2, MAX_STARTS] {
                let map = GameMap::generate_for_players(kind, 12345, HALF, players);
                for i in -HALF..=HALF {
                    for (x, z) in [(i, HALF), (i, -HALF), (HALF, i), (-HALF, i)] {
                        let rim = if kind == MapKind::InlandSea {
                            Terrain::Land
                        } else {
                            Terrain::Water
                        };
                        assert_eq!(map.terrain(x, z), rim, "{kind:?} ({x}, {z})");
                    }
                }
            }
        }
        let map = GameMap::generate(MapKind::Islands, 12345, HALF);
        assert_eq!(map.terrain(HALF + 1, 0), Terrain::Water);
    }

    #[test]
    fn random_is_one_reproducible_opening_for_the_whole_map() {
        let inland = (0..1000)
            .filter(|&seed| Opening::Random.resolve(seed) == Opening::Inland)
            .count();
        assert!((650..750).contains(&inland));
        for kind in MapKind::CHOICES {
            for seed in [1, 7, 99] {
                let generate =
                    |opening| GameMap::generate_with_opening(kind, seed, HALF, 4, opening);
                let explicit = generate(Opening::Random.resolve(seed));
                assert_eq!(generate(Opening::Random).digest(), explicit.digest());
                assert_eq!(
                    generate(Opening::Waterside).digest(),
                    GameMap::generate_for_players(kind, seed, HALF, 4).digest()
                );
            }
        }
    }

    #[test]
    fn map_names_parse() {
        assert_eq!(MapKind::parse("islands"), Some(MapKind::Islands));
        assert_eq!(MapKind::parse("east-west"), Some(MapKind::EastWest));
        assert_eq!(MapKind::parse("NorthSouth"), Some(MapKind::NorthSouth));
        assert_eq!(MapKind::parse("Open Land"), Some(MapKind::Open));
        assert_eq!(MapKind::parse("swamp"), None);
    }

    #[test]
    fn old_setups_naming_continents_load_as_islands() {
        let kind: MapKind = ron::from_str("Continents").unwrap();
        assert_eq!(kind, MapKind::Islands);
    }

    #[test]
    fn nearest_land_steps_ashore() {
        let map = GameMap::generate(MapKind::Islands, 12345, HALF);
        let (sx, sz) = map.starts()[0];
        assert_eq!(map.nearest_land(sx + 0.3, sz, 4), Some((sx + 0.3, sz)));
        let mut x = sx as i32;
        while map.terrain(x + 1, sz as i32) == Terrain::Land {
            x += 1;
        }
        // Two tiles out to sea, the nearest land is the shore tile.
        let shore = map.nearest_land(x as f32 + 2.0, sz, 4).unwrap();
        assert!(map.is_land(shore.0, shore.1));
        assert!(
            (shore.0 - x as f32).abs() <= 1.0,
            "{shore:?} vs shore x {x}"
        );
        // Far out at sea there may be nothing within reach.
        assert_eq!(map.nearest_land(0.0, HALF as f32, 3), None);
    }

    /// Every map kind for a few seeds and player counts.
    fn climate_samples() -> impl Iterator<Item = (MapKind, u64, usize)> {
        [
            MapKind::Islands,
            MapKind::EastWest,
            MapKind::NorthSouth,
            MapKind::Open,
        ]
        .into_iter()
        .flat_map(|kind| {
            [2, 5, MAX_STARTS].into_iter().flat_map(move |players| {
                [3, 7922, 15841, 23760, 31679, 99].map(|seed| (kind, seed, players))
            })
        })
    }

    /// Each connected patch of one biome (tiles joined along their sides):
    /// its biome and size.
    fn biome_patches(map: &GameMap) -> Vec<(Biome, usize)> {
        let mut seen = vec![false; map.biomes.len()];
        let mut patches = Vec::new();
        for start in 0..map.biomes.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let biome = map.biomes[start];
            let (mut stack, mut size) = (vec![start], 0);
            while let Some(i) = stack.pop() {
                size += 1;
                for j in beside(i, map.side) {
                    if !seen[j] && map.biomes[j] == biome {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
            patches.push((biome, size));
        }
        patches
    }

    #[test]
    fn winter_never_touches_desert() {
        for (kind, seed, players) in climate_samples() {
            let map = GameMap::generate_for_players(kind, seed, HALF, players);
            for z in -HALF..=HALF {
                for x in -HALF..=HALF {
                    if map.biome(x, z) != Biome::Winter {
                        continue;
                    }
                    // Not along a side, nor even at a corner.
                    for (dx, dz) in COMPASS {
                        let (nx, nz) = (x + dx.round() as i32, z + dz.round() as i32);
                        assert_ne!(
                            map.biome(nx, nz),
                            Biome::Desert,
                            "{kind:?}, seed {seed}, {players} players: ({x}, {z}) and ({nx}, {nz})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn biomes_come_in_broad_regions() {
        let mut kinds_of_map = [0; 4];
        for (kind, seed, players) in climate_samples() {
            let map = GameMap::generate_for_players(kind, seed, HALF, players);
            let tiles = map.biomes.len();
            let patches = biome_patches(&map);
            // No speckles: every patch is a sizeable stretch of the map.
            for &(biome, size) in &patches {
                assert!(
                    size * 100 >= tiles,
                    "{kind:?}, seed {seed}, {players} players: a {biome:?} patch of {size} tiles"
                );
            }
            let present = Biome::ALL
                .iter()
                .filter(|&&b| patches.iter().any(|&(pb, _)| pb == b))
                .count();
            kinds_of_map[present] += 1;
        }
        // Most maps show more than one climate, and some all three.
        let samples: usize = kinds_of_map.iter().sum();
        assert!(
            kinds_of_map[1] * 4 <= samples,
            "1/2/3 biomes: {kinds_of_map:?}"
        );
        assert!(
            kinds_of_map[3] * 5 >= samples,
            "1/2/3 biomes: {kinds_of_map:?}"
        );
    }

    #[test]
    fn each_island_is_one_biome() {
        for players in 2..=MAX_STARTS {
            for seed in [1, 99, 2024, 12345, 31679] {
                let map = GameMap::generate_for_players(MapKind::Islands, seed, HALF, players);
                let regions = map.land_regions();
                let mut counts = vec![[0usize; 3]; regions.sizes().len()];
                for (i, &region) in regions.regions.iter().enumerate() {
                    if region != 0 {
                        counts[region as usize - 1][map.biomes[i] as usize] += 1;
                    }
                }
                for (region, count) in counts.iter().enumerate() {
                    let size: usize = count.iter().sum();
                    if size < 2_000 {
                        continue; // a rock off the coast
                    }
                    let most = *count.iter().max().unwrap();
                    assert!(
                        most * 10 >= size * 9,
                        "seed {seed}, {players} players: island {region} is {count:?}"
                    );
                }
            }
        }
        // Across seeds the islands of one map differ often enough.
        let varied = (0..20)
            .filter(|&seed| {
                let map = GameMap::generate_for_players(MapKind::Islands, seed, HALF, 4);
                let starts = map.starts().iter();
                let biomes: std::collections::BTreeSet<u8> =
                    starts.map(|&(x, z)| map.biome_at(x, z) as u8).collect();
                biomes.len() > 1
            })
            .count();
        assert!(varied >= 12, "{varied} of 20 maps mix biomes");
    }

    #[test]
    fn the_same_seed_gives_the_same_biomes() {
        for kind in MapKind::CHOICES {
            let a = GameMap::generate_for_players(kind, 4242, HALF, 4);
            let b = GameMap::generate_for_players(kind, 4242, HALF, 4);
            assert_eq!(a.biomes, b.biomes, "{kind:?}");
            assert_eq!(a.digest(), b.digest());
        }
        // The layout moves with the seed.
        let layouts: std::collections::BTreeSet<Vec<u8>> = (0..8)
            .map(|seed| {
                let map = GameMap::generate(MapKind::EastWest, seed, 64);
                map.biomes.iter().step_by(97).map(|&b| b as u8).collect()
            })
            .collect();
        assert!(layouts.len() >= 6, "{} layouts", layouts.len());
    }

    #[test]
    fn the_digest_covers_biomes_and_the_terrain_digest_does_not() {
        let map = GameMap::generate(MapKind::EastWest, 12345, 64);
        assert_eq!(map.compute_digests(), (map.terrain_digest(), map.digest()));
        assert_ne!(map.terrain_digest(), map.digest());
        let mut thawed = map.clone();
        let i = thawed
            .biomes
            .iter()
            .position(|&b| b != Biome::Temperate)
            .unwrap_or(0);
        thawed.biomes[i] = if thawed.biomes[i] == Biome::Temperate {
            Biome::Winter
        } else {
            Biome::Temperate
        };
        let (terrain, whole) = thawed.compute_digests();
        assert_ne!(whole, map.digest());
        assert_eq!(terrain, map.terrain_digest());
    }

    #[test]
    fn a_map_lists_each_climate_it_has_once() {
        let mut map = sketch(&["...", "...", "..."]);
        assert_eq!(map.biomes_present(), [Biome::Temperate]);
        map.biomes[0] = Biome::Desert;
        map.biomes[4] = Biome::Desert;
        assert_eq!(map.biomes_present(), [Biome::Temperate, Biome::Desert]);
        map.biomes = vec![Biome::Winter; 9];
        assert_eq!(map.biomes_present(), [Biome::Winter]);
        map.biomes.clear();
        assert_eq!(map.biomes_present(), [Biome::Temperate]);
    }

    #[test]
    fn biomes_are_read_by_tile_and_clamp_at_the_edge() {
        let mut map = sketch(&["...", "...", "..."]);
        map.biomes[0] = Biome::Winter; // tile (-1, -1)
        map.biomes[8] = Biome::Desert; // tile (1, 1)
        assert_eq!(map.biome(-1, -1), Biome::Winter);
        assert_eq!(map.biome_at(-1.4, -0.6), Biome::Winter);
        assert_eq!(map.biome_at(0.0, 0.0), Biome::Temperate);
        // Past the edge is the nearest edge tile.
        assert_eq!(map.biome(-9, -4), Biome::Winter);
        assert_eq!(map.biome(5, 30), Biome::Desert);
        assert_eq!(map.biome_at(f32::NAN, 0.0), Biome::Temperate);
    }

    #[test]
    fn open_map_is_all_land() {
        let map = GameMap::generate(MapKind::Open, 1, 16);
        assert_eq!(land_fraction(&map), 1.0);
        assert!(map.is_land(0.0, 0.0));
        assert!(!map.is_land(17.0, 0.0));
        assert!(!map.is_land(f32::NAN, 0.0));
    }
}
