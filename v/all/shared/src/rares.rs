//! Rare resources: sites on the map (a herd of horses, a salt pan, a vein
//! of copper) that a player's merchants set up camp at. While one of their
//! merchants is camped at a site, the player has its rare: its bonus
//! (`Effect`s, counted in their modifiers like a wonder's) and a little of
//! its resource every minute from each merchant there. A rare counts once
//! however many sites of it a player works. Several players may work the
//! same site, a merchant to each of its [`MERCHANT_SPOTS`].
//!
//! A site's rare is hidden until its age (`revealed_in` in
//! `assets/data/rares.roe`): a player sees an unmarked outcrop until they
//! reach it, and their merchants can't work it before. Sites are placed
//! when a match starts and never change, so like resource nodes they are
//! part of the map and not of the snapshots ([`MapRare`]).

use serde::{Deserialize, Serialize};

use crate::effects::Effect;
use crate::ids::EntityId;
use crate::resources::ResourceType;
use crate::StateHasher;

/// A rare resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Rare {
    Horses,
    Salt,
    Copper,
    Marble,
    Papyrus,
    Furs,
    Wine,
    Spices,
    Cotton,
    Iron,
    Silk,
    Gems,
    Sulphur,
    Coal,
    Rubber,
    Uranium,
}

impl Rare {
    /// Every rare. The data must define each exactly once.
    pub const ALL: [Rare; 16] = [
        Rare::Horses,
        Rare::Salt,
        Rare::Copper,
        Rare::Marble,
        Rare::Papyrus,
        Rare::Furs,
        Rare::Wine,
        Rare::Spices,
        Rare::Cotton,
        Rare::Iron,
        Rare::Silk,
        Rare::Gems,
        Rare::Sulphur,
        Rare::Coal,
        Rare::Rubber,
        Rare::Uranium,
    ];

    /// Its name in art: the site's sprite and its portrait (`rare_horses`).
    pub fn art(self) -> &'static str {
        match self {
            Rare::Horses => "rare_horses",
            Rare::Salt => "rare_salt",
            Rare::Copper => "rare_copper",
            Rare::Marble => "rare_marble",
            Rare::Papyrus => "rare_papyrus",
            Rare::Furs => "rare_furs",
            Rare::Wine => "rare_wine",
            Rare::Spices => "rare_spices",
            Rare::Cotton => "rare_cotton",
            Rare::Iron => "rare_iron",
            Rare::Silk => "rare_silk",
            Rare::Gems => "rare_gems",
            Rare::Sulphur => "rare_sulphur",
            Rare::Coal => "rare_coal",
            Rare::Rubber => "rare_rubber",
            Rare::Uranium => "rare_uranium",
        }
    }
}

/// The art of a site whose rare its viewer can't see yet.
pub const HIDDEN_ART: &str = "rare_hidden";

/// A site is a square this many tiles across: nothing may be built on it.
pub const SITE_SIZE: u32 = 2;

/// Merchants that can camp at one site, whoever's they are.
pub const MERCHANT_SPOTS: usize = 4;

/// How far from a site's middle its merchants camp, in tiles.
pub const SPOT_REACH: f32 = 1.75;

/// How long a merchant takes to set up camp once at its spot, in seconds.
/// It packs up at once, and its rare goes with it.
pub const DEPLOY_SECONDS: u32 = 8;

/// How much more a merchant camped at a site inside its owner's borders
/// brings in, in percent, before taxation adds to it.
pub const OWN_LAND_PERCENT: u32 = 25;

/// A merchant on its owner's land brings in this share of their taxation's
/// percent more (a third: Taxation III's 150% adds 50%).
pub const TAX_SHARE_DIVISOR: u32 = 3;

/// Where merchant spot `index` (0..[`MERCHANT_SPOTS`]) of a site at
/// (x, z) is: one on each side of it, along the grid's axes.
pub fn spot(site: (f32, f32), index: usize) -> (f32, f32) {
    let (dx, dz) = match index % MERCHANT_SPOTS {
        0 => (1.0, 0.0),
        1 => (0.0, 1.0),
        2 => (-1.0, 0.0),
        _ => (0.0, -1.0),
    };
    (site.0 + dx * SPOT_REACH, site.1 + dz * SPOT_REACH)
}

/// What a camped merchant brings in, in percent of its rare's
/// `per_minute`: its owner's gathering bonus for the resource, and on their
/// own land [`OWN_LAND_PERCENT`] and a share of their taxation.
pub fn merchant_percent(on_own_land: bool, tax_percent: u32, gather_bonus: i32) -> u32 {
    let base = (100 + gather_bonus.max(-100)) as u32;
    if on_own_land {
        base + OWN_LAND_PERCENT + tax_percent / TAX_SHARE_DIVISOR
    } else {
        base
    }
}

/// A rare's definition, from `assets/data/rares.roe`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RareDef {
    pub rare: Rare,
    pub name: String,
    pub description: String,
    /// The age from which a player sees the rare and can work it (an age's
    /// id in `techs.roe`).
    pub revealed_in: String,
    /// What each merchant camped at one of its sites brings in.
    pub resource: ResourceType,
    pub per_minute: u32,
    /// What holding it gives (counted once, however many sites).
    pub effects: Vec<Effect>,
}

/// A rare resource site on the map. Sites are placed when a match starts
/// and never move, change or go, so like resource nodes they are part of
/// the map and not of the snapshots: the sim keeps their list, in id order,
/// and a client reads it once per match.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapRare {
    pub id: EntityId,
    pub rare: Rare,
    pub position: [f32; 3],
}

impl MapRare {
    pub fn at(&self) -> (f32, f32) {
        (self.position[0], self.position[2])
    }

    /// Fold the site into `hasher`: a list of sites is hashed in id order.
    pub fn hash_into(&self, hasher: &mut StateHasher) {
        hasher.u64(self.id.0);
        hasher.u8(self.rare as u8);
        for coordinate in self.position {
            hasher.f32(coordinate);
        }
    }
}

/// A merchant's camp: the site it was sent to, and whether it has set up
/// there (its owner has the site's rare while it has).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerchantState {
    pub site: EntityId,
    pub deployed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rare_has_its_own_art() {
        let mut names: Vec<&str> = Rare::ALL.iter().map(|r| r.art()).collect();
        names.push(HIDDEN_ART);
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn spots_lie_round_the_site() {
        let spots: Vec<(f32, f32)> = (0..MERCHANT_SPOTS).map(|i| spot((3.0, -2.0), i)).collect();
        for (i, a) in spots.iter().enumerate() {
            let d = crate::distance(a.0, a.1, 3.0, -2.0);
            assert!((d - SPOT_REACH).abs() < 1e-5);
            // Clear of the site itself.
            assert!(d > SITE_SIZE as f32 / 2.0);
            for b in &spots[i + 1..] {
                assert!(crate::distance(a.0, a.1, b.0, b.1) > 1.0);
            }
        }
    }

    #[test]
    fn a_merchant_at_home_brings_in_more() {
        assert_eq!(merchant_percent(false, 150, 0), 100);
        assert_eq!(merchant_percent(true, 0, 0), 100 + OWN_LAND_PERCENT);
        assert_eq!(merchant_percent(true, 150, 10), 110 + OWN_LAND_PERCENT + 50);
        assert_eq!(merchant_percent(false, 0, -200), 0);
    }
}
