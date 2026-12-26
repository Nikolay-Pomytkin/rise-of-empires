//! What units wear: every look the manifest has for them, and the sheets of
//! those that are loaded.

use std::collections::HashSet;

use shared::{Culture, SignatureArt, UnitType};

use super::{era_key, looks, unit_art, CitizenArt, UnitLook};

/// The looks of citizens and all other units, by manifest name
/// (`citizen_asian`, `archer_industrial`).
///
/// A unit's look is asked for several times a frame, for every unit on the
/// map. So which looks a unit has in each culture and era is worked out
/// once, as places in the list of them all: [`Self::worn`] makes no names.
#[derive(Default)]
pub(super) struct Wardrobe {
    /// In the order of their names, with their sheets while they are loaded.
    looks: Vec<(String, Option<CitizenArt>)>,
    /// The places in `looks` to try, best first ([`looks`]), for every unit
    /// in every culture and era ([`Self::row`]).
    tries: Vec<[Option<u16>; 4]>,
    /// Signature looks have no regional fallbacks. Resolve their sheet
    /// indices once, outside the per-unit drawing and prefetch loops.
    signatures: [Option<u16>; SignatureArt::ALL.len()],
    /// How many eras there are.
    eras: usize,
}

impl Wardrobe {
    /// For the looks called `names`. `eras` say what each era adds to a
    /// name, and `own` are the names that are the European look only
    /// (`own_era_looks`).
    pub(super) fn new<'a>(
        names: impl IntoIterator<Item = &'a String>,
        eras: &[Option<String>],
        own: &HashSet<String>,
    ) -> Self {
        let mut names: Vec<&String> = names.into_iter().collect();
        names.sort_unstable();
        let place = |name: &str| {
            let place = names.binary_search_by(|s| s.as_str().cmp(name)).ok()?;
            u16::try_from(place).ok()
        };
        let units = UnitType::ALL.len() * Culture::ALL.len() * (eras.len() + 1);
        let mut wardrobe = Self {
            looks: Vec::new(),
            tries: vec![[None; 4]; units],
            signatures: [None; SignatureArt::ALL.len()],
            eras: eras.len(),
        };
        for model in SignatureArt::ALL {
            wardrobe.signatures[model as usize] = place(model.key());
        }
        for unit in UnitType::ALL {
            let name = match unit {
                UnitType::Citizen => "citizen",
                _ => match unit_art(unit) {
                    Some(name) => name,
                    None => continue,
                },
            };
            for culture in Culture::ALL {
                for era in 0..=eras.len() as u8 {
                    let wanted = looks(name, culture, era_key(eras, era), own);
                    let row = wardrobe.row(unit, culture, era);
                    let places = wanted.iter().filter_map(|name| place(name));
                    for (at, place) in wardrobe.tries[row].iter_mut().zip(places) {
                        *at = Some(place);
                    }
                }
            }
        }
        wardrobe.looks = names.into_iter().map(|name| (name.clone(), None)).collect();
        wardrobe
    }

    /// Where a unit's places are in `tries`. An era there isn't has no looks
    /// of its own, like era 0.
    fn row(&self, unit: UnitType, culture: Culture, era: u8) -> usize {
        let era = usize::from(era);
        let era = if era <= self.eras { era } else { 0 };
        (unit as usize * Culture::ALL.len() + culture as usize) * (self.eras + 1) + era
    }

    /// The best look of `unit` that is loaded.
    pub(super) fn worn(
        &self,
        unit: UnitType,
        culture: Culture,
        look: impl Into<UnitLook>,
    ) -> Option<&CitizenArt> {
        self.worn_look(unit, culture, look.into())
            .map(|(_, look)| look)
    }

    /// Also give the actual manifest name, even for a fallback look.
    pub(super) fn worn_look(
        &self,
        unit: UnitType,
        culture: Culture,
        look: UnitLook,
    ) -> Option<(&str, &CitizenArt)> {
        let era = match look {
            UnitLook::Era(era) => era,
            UnitLook::Signature(key) => {
                let place = self.signatures[key as usize]?;
                let (name, art) = &self.looks[usize::from(place)];
                return Some((name, art.as_ref()?));
            }
        };
        let tries = self.tries.get(self.row(unit, culture, era))?;
        tries.iter().flatten().find_map(|&place| {
            let (name, look) = &self.looks[usize::from(place)];
            Some((name.as_str(), look.as_ref()?))
        })
    }

    fn find(&mut self, name: &str) -> Option<&mut Option<CitizenArt>> {
        let place = self
            .looks
            .binary_search_by(|(look, _)| look.as_str().cmp(name))
            .ok()?;
        Some(&mut self.looks[place].1)
    }

    /// The look called `name`, made by `load` if it isn't loaded. `None` if
    /// there is no such look.
    pub(super) fn load(
        &mut self,
        name: &str,
        load: impl FnOnce() -> CitizenArt,
    ) -> Option<&CitizenArt> {
        Some(self.find(name)?.get_or_insert_with(load))
    }

    /// Let go of the look called `name`.
    pub(super) fn let_go(&mut self, name: &str) -> Option<CitizenArt> {
        self.find(name)?.take()
    }

    /// Those that are loaded, with their names.
    pub(super) fn loaded(&self) -> impl Iterator<Item = (&str, &CitizenArt)> {
        self.looks
            .iter()
            .filter_map(|(name, art)| Some((name.as_str(), art.as_ref()?)))
    }

    pub(super) fn loaded_mut(&mut self) -> impl Iterator<Item = &mut CitizenArt> {
        self.looks.iter_mut().filter_map(|(_, art)| art.as_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{era_keys, wonder_names, Catalog, Manifest, MANIFEST};
    use super::*;
    use bevy::math::Vec2;
    use bevy::sprite::Anchor;

    fn catalog() -> Catalog {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        Catalog::new(manifest, &wonder_names(), &era_keys())
    }

    fn wardrobe(catalog: &Catalog) -> Wardrobe {
        Wardrobe::new(
            catalog.citizens.keys().chain(catalog.units.keys()),
            &era_keys(),
            &catalog.own_era_looks,
        )
    }

    /// A look without sheets, known by its number.
    fn look(number: usize) -> CitizenArt {
        CitizenArt {
            fall: None,
            anims: Default::default(),
            shared_heading: false,
            directions: number,
            size: Vec2::ONE,
            anchor: Anchor::CENTER,
            footprint: 1.0,
            bytes: 0,
        }
    }

    #[test]
    fn a_unit_wears_the_first_of_its_looks_that_is_loaded() {
        let catalog = catalog();
        let keys = era_keys();
        let mut names: Vec<&String> = catalog
            .citizens
            .keys()
            .chain(catalog.units.keys())
            .collect();
        names.sort();
        // All of them, none, and every way to leave out two of three.
        let loaded: [fn(usize) -> bool; 5] = [
            |_| true,
            |_| false,
            |number| number % 3 == 0,
            |number| number % 3 == 1,
            |number| number % 3 == 2,
        ];
        let mut worn = HashSet::new();
        let empires = sim::load_empire_data();
        for is_loaded in loaded {
            let mut wardrobe = wardrobe(&catalog);
            for (number, name) in names.iter().enumerate() {
                if is_loaded(number) {
                    wardrobe.load(name, || look(number)).unwrap();
                }
            }
            for empire in empires.all_empires() {
                for spec in &empire.unique_units {
                    let model = spec.art;
                    let kind = spec.replaces;
                    let expected = names
                        .iter()
                        .position(|name| name.as_str() == model.key())
                        .unwrap();
                    let found = wardrobe
                        .worn(kind, empire.culture, UnitLook::Signature(model))
                        .map(|art| art.directions);
                    assert_eq!(found, is_loaded(expected).then_some(expected));
                    worn.extend(found);
                }
            }
            for unit in UnitType::ALL {
                for culture in Culture::ALL {
                    // An era there isn't is drawn plain, as any without art.
                    for era in 0..=keys.len() as u8 + 2 {
                        let by_name = match unit {
                            UnitType::Citizen => Some("citizen"),
                            _ => unit_art(unit),
                        };
                        let by_name = by_name.and_then(|name| {
                            let key = era_key(&keys, era);
                            looks(name, culture, key, &catalog.own_era_looks)
                                .iter()
                                .filter_map(|name| names.iter().position(|n| *n == name))
                                .find(|&number| is_loaded(number))
                        });
                        let found = wardrobe.worn(unit, culture, era).map(|art| art.directions);
                        assert_eq!(found, by_name, "{unit:?} {culture:?} in era {era}");
                        worn.extend(found);
                    }
                }
            }
        }
        assert_eq!(worn.len(), names.len(), "a look that no unit ever wears");
    }

    #[test]
    fn a_look_is_loaded_once_and_gone_when_let_go() {
        let catalog = catalog();
        let mut wardrobe = wardrobe(&catalog);
        let scout = |wardrobe: &Wardrobe| {
            let look = wardrobe.worn(UnitType::Scout, Culture::European, 2);
            look.map(|art| art.directions)
        };
        assert_eq!(scout(&wardrobe), None);
        wardrobe.load("scout", || look(1));
        wardrobe.load("scout", || panic!("loaded twice"));
        assert_eq!(scout(&wardrobe), Some(1));
        assert_eq!(wardrobe.loaded().count(), 1);
        assert_eq!(wardrobe.loaded_mut().count(), 1);
        assert_eq!(wardrobe.let_go("scout").map(|art| art.directions), Some(1));
        assert_eq!(scout(&wardrobe), None);
        assert!(wardrobe.let_go("scout").is_none());
        // Nor is there a look that the manifest doesn't have.
        assert!(wardrobe.load("unicorn", || look(2)).is_none());
        assert_eq!(wardrobe.loaded().count(), 0);
    }
}
