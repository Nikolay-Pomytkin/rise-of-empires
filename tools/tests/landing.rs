use shared::UnitType;

// The landing page is static. Check its four era slots against the same
// definitions that supply the game and wiki, including late starts.
#[test]
fn landing_page_shows_every_upgrade_line_in_its_eras() {
    let defs = sim::GameData::embedded().unit_defs;
    let mut expected = Vec::new();
    for unit in UnitType::ALL {
        if defs.tiers(unit) < 2 {
            continue;
        }
        let mut eras = [""; 4];
        for tier in 1..=defs.tiers(unit) {
            let def = defs.for_tier(unit, tier).unwrap();
            eras[usize::from(def.era() - 1)] = &def.name;
        }
        expected.push(eras.join("|"));
    }

    let mut actual: Vec<_> = include_str!("../../site/index.html")
        .split("data-units=\"")
        .skip(1)
        .map(|attrs| attrs.split_once('"').unwrap().0)
        .collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}
