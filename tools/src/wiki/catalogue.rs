//! The wiki's catalogue: a page for every unit, building and empire, and
//! one for the ages and technologies, all made from the game's data.

use std::fmt::Write as _;

use shared::{
    BuildingCategory, BuildingType, Culture, Domain, Effect, Placement, ResourceType, UnitType,
};
use sim::systems::Strategy;

use super::{
    building_art, building_page, cost, culture_name, esc, in_culture, infobox, navbox,
    plain_portrait, portrait, resource_name, seconds, tiles, unit_art, unit_page, Data, Page, Wiki,
};

pub(super) fn add(wiki: &mut Wiki, data: &Data) {
    wiki.add("units.html", units_index(data));
    for unit in UnitType::ALL {
        wiki.add(unit_page(unit), unit_article(data, unit));
    }
    wiki.add("buildings.html", buildings_index(data));
    wiki.add("wonders.html", wonders_page(data));
    for building in BuildingType::ALL {
        wiki.add(building_page(building), building_article(data, building));
    }
    wiki.add("technologies.html", technologies(data));
    wiki.add("rares.html", rares_page(data));
    wiki.add("goals.html", goals_page(data));
    wiki.add("empires.html", empires_index(data));
    for empire in &data.empires {
        wiki.add(&empire_page(empire), empire_article(data, empire));
    }
}

pub(super) fn empire_page(empire: &shared::EmpireDef) -> String {
    format!("{}.html", empire.id.0.replace('_', "-"))
}

// ---------------------------------------------------------------------------
// Units
// ---------------------------------------------------------------------------

/// What a unit is for, in a line. The stats say the rest.
fn role(unit: UnitType) -> &'static str {
    match unit {
        UnitType::Citizen => {
            "Builds and repairs, and works farms, lumber camps, mines and oil wells. Strikes back with its tools when hit."
        }
        UnitType::Infantry => "Foot soldiers with spears, then pikes and bayonets. The answer to horsemen, and of all soldiers the hardest on buildings.",
        UnitType::FishingBoat => "Nets food and gold at a fish site, and stays there.",
        UnitType::Warship => "A regular warship. Faster than a heavy warship and strong against it in a fleet battle.",
        UnitType::HeavyWarship => "A slow siege ship with plenty of hit points. Outranges regular warships and hits buildings on shore hard, but fares poorly against a fleet.",
        UnitType::Scholar => "Goes into a university and works there for knowledge. Let out, it works as a citizen until it is called back in.",
        UnitType::Scout => "Quick and far-sighted, and spared attrition. Can explore by itself.",
        UnitType::Archer => "Shoots from a distance. Strong against infantry; easy prey for cavalry.",
        UnitType::Cavalry => "Fast and hard-hitting. Rides down archers and anyone working the fields.",
        UnitType::MountedArcher => "An archer on horseback. It keeps its distance by itself: when infantry come near it rides off, turns and shoots again. Told to hold its ground, it loses to them.",
        UnitType::Catapult => "A siege engine. Heavy against buildings, light against people; keep it behind an army.",
        UnitType::Trebuchet => "The longest reach in the game. Brings down walls from out of their sight; helpless up close.",
        UnitType::Caravan => "Carries goods between two of your cities for gold. Each settled city supports one caravan. Never fights.",
        UnitType::Merchant => "Camps at a rare resource site to earn income and an empire-wide bonus. You can send one merchant per site. Never fights. See <a href=\"rares.html\">Rare resources</a>.",
        UnitType::Squadron => "Aircraft, three to a squadron. They live at an airfield and fly by its orders: bomb a place, or cover one. Made for buildings, ships and siege engines, and little use against soldiers.",
    }
}

fn unit_name(data: &Data, unit: UnitType) -> &str {
    &data.unit(unit).name
}

fn unit_link(data: &Data, unit: UnitType) -> String {
    format!(
        r#"<a href="{}">{}</a>"#,
        unit_page(unit),
        esc(unit_name(data, unit))
    )
}

fn building_link(data: &Data, building: BuildingType) -> String {
    format!(
        r#"<a href="{}">{}</a>"#,
        building_page(building),
        esc(&data.building(building).name)
    )
}

/// Buildings that train a unit.
fn trained_at(data: &Data, unit: UnitType) -> Vec<BuildingType> {
    BuildingType::ALL
        .into_iter()
        .filter(|building| data.building(*building).trains.contains(&unit))
        .collect()
}

fn unit_portrait(unit: UnitType, culture: Culture, name: &str, class: &str) -> String {
    let (art, cultural) = unit_art(unit);
    let art = if cultural {
        in_culture(art, culture)
    } else {
        art.to_owned()
    };
    portrait(&art, name, class)
}

/// Attack, as the stat line reads it: "6 (melee)", "5 (range 5)", "3 bombs
/// of 100".
fn attack_line(def: &sim::UnitDef) -> String {
    if !def.fights() {
        return "None".to_owned();
    }
    if let Some(flight) = def.flight {
        return format!("{} bombs of {}", flight.bombs, def.attack);
    }
    if def.is_ranged() {
        format!("{} (range {})", def.attack, tiles(def.attack_range))
    } else {
        format!("{} (melee)", def.attack)
    }
}

/// Blows to bring down `hp` at `damage` a blow.
fn blows(hp: u32, damage: u32) -> u32 {
    hp.div_ceil(damage.max(1))
}

/// Damage a blow of `def`'s (a bomb, for aircraft on the ground's units)
/// does to `target`, as first trained. `None` for a unit that can't hit
/// aircraft in flight.
fn dealt(data: &Data, def: &sim::UnitDef, target: UnitType) -> Option<u32> {
    let victim = data.unit(target);
    if victim.flight.is_none() {
        return Some(def.damage_to_unit(target, victim.armor, 0));
    }
    (def.vs_air > 0).then(|| def.damage_to_aircraft(victim.armor, 0))
}

/// The soldiers whose own weapons reach aircraft, tier by tier.
fn shoots_at_aircraft(data: &Data) -> impl Iterator<Item = &sim::UnitDef> {
    let all = data.game.unit_defs.units.iter();
    all.filter(|def| def.vs_air > 0 && def.flight.is_none())
}

/// Those soldiers, and how much of their attack each does.
pub(super) fn against_aircraft(data: &Data) -> String {
    let soldiers = shoots_at_aircraft(data).map(|def| {
        format!(
            "<a href=\"{}\">{}</a> ({}%)",
            unit_page(def.unit_type),
            esc(&def.name),
            def.vs_air
        )
    });
    soldiers.collect::<Vec<_>>().join(", ")
}

/// The ships with guns for aircraft and nothing else.
pub(super) fn ships_against_aircraft(data: &Data) -> String {
    let all = data.game.unit_defs.units.iter();
    let ships = all.filter(|def| def.flak.is_some()).map(|def| {
        format!(
            "<a href=\"{}\">{}</a>",
            unit_page(def.unit_type),
            esc(&def.name)
        )
    });
    ships.collect::<Vec<_>>().join(" and the ")
}

fn fighters(data: &Data) -> Vec<UnitType> {
    UnitType::ALL
        .into_iter()
        .filter(|unit| data.unit(*unit).fights())
        .collect()
}

fn units_index(data: &Data) -> Page {
    let mut body = String::from("<p>Every unit and its stats as first trained. Most upgrade once an era, to a new name and new numbers, by research at the building that trains them: see each unit's page.</p>\n");
    body.push_str(
        "<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Unit</th><th>Cost</th><th>Trained at</th><th>HP</th><th>Attack</th><th>Armour</th><th>Speed</th><th>Sight</th></tr></thead>\n<tbody>\n",
    );
    for unit in UnitType::ALL {
        let def = data.unit(unit);
        let at: Vec<String> = trained_at(data, unit)
            .into_iter()
            .map(|building| building_link(data, building))
            .collect();
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{icon}{link}</td><td>{cost}</td><td>{at}</td><td>{hp}</td><td>{attack}</td><td>{armor}</td><td>{speed}</td><td>{sight}</td></tr>",
            icon = unit_portrait(unit, Culture::European, "", "icon"),
            link = unit_link(data, unit),
            cost = cost(&def.cost),
            at = at.join(", "),
            hp = def.hp,
            attack = attack_line(def),
            armor = def.armor,
            speed = def.speed,
            sight = tiles(def.sight),
        );
    }
    body.push_str("</tbody></table></div>\n");

    body.push_str("<h2 id=\"counters\">Counters</h2>\n<p>Blows each unit (row) needs to bring down each other unit (column). Gold cells are where the attacker has a bonus.</p>\n");
    body.push_str(&counter_chart(data));
    Page {
        body,
        ..Page::new(
            "Units",
            "Every unit in Rise of Empires: costs, stats and counters.",
        )
    }
}

fn counter_chart(data: &Data) -> String {
    let mut html =
        String::from("<div class=\"table-wrap\"><table class=\"counters\">\n<thead><tr><th></th>");
    for target in UnitType::ALL {
        let _ = write!(
            html,
            "<th scope=\"col\"><a href=\"{}\" title=\"{name}\">{}</a></th>",
            unit_page(target),
            unit_portrait(target, Culture::European, unit_name(data, target), "icon"),
            name = esc(unit_name(data, target)),
        );
    }
    html.push_str("</tr></thead>\n<tbody>\n");
    for attacker in fighters(data) {
        let def = data.unit(attacker);
        let _ = write!(
            html,
            "<tr><th scope=\"row\">{}</th>",
            unit_link(data, attacker)
        );
        for target in UnitType::ALL {
            let n = dealt(data, def, target).map_or_else(
                || "–".to_owned(),
                |damage| blows(data.unit(target).hp, damage).to_string(),
            );
            let bonus = def.percent_vs(target) > 100;
            let class = if bonus { " class=\"bonus\"" } else { "" };
            let _ = write!(html, "<td{class}>{n}</td>");
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</tbody></table></div>\n");
    html
}

fn unit_article(data: &Data, unit: UnitType) -> Page {
    let def = data.unit(unit);
    let name = def.name.clone();
    let mut cost_line = cost(&def.cost);
    if def.cost_step != shared::ResourceBundle::ZERO {
        let _ = write!(
            cost_line,
            ", plus {} for each one ordered before",
            cost(&def.cost_step)
        );
    }
    let trained: Vec<String> = trained_at(data, unit)
        .into_iter()
        .map(|building| building_link(data, building))
        .collect();
    let moves = match def.domain {
        Domain::Sea => "Water".to_owned(),
        Domain::Air => "Takes off from its base, and flies over anything".to_owned(),
        _ => "Land; rows across water once you have a <a href=\"dockyard.html\">dockyard</a>"
            .to_owned(),
    };
    let rate = if def.fights() && def.flight.is_none() {
        seconds(def.attack_cooldown_ticks)
    } else {
        String::new()
    };
    let speed = match def.flight {
        Some(flight) => format!(
            "{} tiles/s, {} without its bombs",
            def.speed,
            def.speed * flight.light_percent as f32 / 100.0
        ),
        None => format!("{} tiles/s", def.speed),
    };
    let (reach, oil) = def.flight.map_or_else(Default::default, |flight| {
        (
            format!("{} tiles from its base", tiles(flight.reach)),
            format!("{} oil a flight", flight.oil),
        )
    });
    let rows = [
        ("Cost", cost_line),
        ("Trained at", trained.join(", ")),
        ("Training", seconds(def.train_time_ticks)),
        ("Hit points", def.hp.to_string()),
        ("Attack", attack_line(def)),
        ("Strikes every", rate),
        ("Armour", def.armor.to_string()),
        ("Speed", speed),
        ("Reach", reach),
        ("Oil", oil),
        ("Sight", format!("{} tiles", tiles(def.sight))),
        ("Population", def.population.to_string()),
        ("Moves on", moves),
    ];
    let mut body = infobox(
        &unit_portrait(unit, Culture::European, &name, "large"),
        &rows,
    );

    let mut notes = Vec::new();
    if let Some(fishing) = def.fishing {
        notes.push(format!(
            "At a fish site it nets {} food and {} gold a minute. Right click a fish site to send it; boats sent together spread over the nearby fish.",
            fishing.food_per_minute, fishing.gold_per_minute
        ));
    }
    if def.explores {
        notes.push("Press <kbd>E</kbd> (or the Explore button) and it explores by itself, making for wherever it will see the most it hasn't, until you give it another order.".to_owned());
    }
    if let Some(flight) = def.flight {
        notes.push(format!(
            "Lives at an {}, with a place kept for it while it is away, and is ordered from there: see <a href=\"combat.html#aircraft\">Aircraft</a>.",
            building_link(data, BuildingType::Airfield)
        ));
        notes.push(format!(
            "Its bombs do all of their attack to buildings, ships and siege engines, and {}% to anyone else.",
            def.vs_units
        ));
        notes.push(format!(
            "Its guns do {} to other aircraft every {} within {} tiles, but not while it carries bombs.",
            def.damage_to_aircraft(0, 0),
            seconds(def.attack_cooldown_ticks),
            tiles(def.attack_range)
        ));
        notes.push(format!(
            "Back from a flight it takes {} seconds to rearm.",
            flight.rearm_seconds
        ));
        notes.push(format!(
            "What can shoot it down: {}, the {}, the {}, and other squadrons. The percentage is how much of its attack a soldier does.",
            against_aircraft(data),
            building_link(data, BuildingType::AntiAirGun),
            ships_against_aircraft(data)
        ));
    } else if def.fights() && def.vs_units < 100 {
        notes.push(format!(
            "Against a unit it has no bonus for, it does only {}% of its attack.",
            def.vs_units
        ));
    }
    let up: Vec<String> = shoots_at_aircraft(data)
        .filter(|def| def.unit_type == unit)
        .map(|def| format!("{} ({}% of its attack)", esc(&def.name), def.vs_air))
        .collect();
    if !up.is_empty() {
        notes.push(format!(
            "Shoots at <a href=\"combat.html#aircraft\">aircraft</a> in its reach once it is a {}, while nobody on the ground is.",
            up.join(" or ")
        ));
    }
    let tiers = data.game.unit_defs.units.iter();
    for ship in tiers.filter(|def| def.unit_type == unit) {
        if let Some(guns) = ship.flak {
            notes.push(format!(
                "Once it is a {} it has guns for <a href=\"combat.html#aircraft\">aircraft</a> too: {} every {} within {} tiles, whatever else it is shooting at. No other ship can hit them.",
                esc(&ship.name),
                guns.attack,
                seconds(guns.cooldown_ticks),
                tiles(guns.range)
            ));
        }
    }
    if def.attrition_immune {
        notes.push("Takes no attrition inside other empires' borders.".to_owned());
    }
    if def.trades {
        notes.push(
            "Walks between two cities or their markets, and is paid gold at each: the farther apart they are, the more. A new one sets out by itself for your farthest city; right click another city or its market to send it there. See <a href=\"economy.html#trade\">Trade</a>."
                .to_owned(),
        );
    }
    for building in BuildingType::ALL {
        if let Some(work) = &data.building(building).work {
            if work.workers == unit && unit != UnitType::Citizen {
                notes.push(format!(
                    "Works inside a {}: {} {} a minute each, up to {}.",
                    building_link(data, building),
                    work.per_minute,
                    work.resource.word(),
                    work.slots
                ));
            }
        }
    }
    if unit == UnitType::Citizen {
        notes.push(
            "See <a href=\"economy.html\">Economy</a> for building, working and finding work."
                .to_owned(),
        );
    }
    if !notes.is_empty() {
        body.push_str("<ul class=\"notes\">\n");
        for note in notes {
            let _ = writeln!(body, "<li>{note}</li>");
        }
        body.push_str("</ul>\n");
    }

    // Its tiers, an era each.
    let tiers = data.game.unit_defs.tiers(unit);
    if tiers > 1 {
        let upgrade = |tier: u8| {
            data.game.tech_tree.techs.iter().find(|tech| {
                tech.effects.iter().any(|effect| {
                    matches!(effect, Effect::UnitUpgrade { unit: u, tier: t } if *u == unit && *t == tier)
                })
            })
        };
        let place = upgrade(2).map(|tech| building_link(data, tech.researched_at));
        let _ = writeln!(
            body,
            "<h2 id=\"tiers\">Upgrades</h2>\n<p>One each era, researched at the {}. Every one you have takes the new tier at once, with the same share of its hit points, and every one you train after comes out at it.</p>",
            place.unwrap_or_default()
        );
        body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Tier</th><th>Era</th><th>Research</th><th>Hit points</th><th>Attack</th><th>Armour</th><th>Cost</th></tr></thead>\n<tbody>\n");
        for tier in 1..=tiers {
            let Some(at) = data.game.unit_defs.for_tier(unit, tier) else {
                continue;
            };
            let era = data
                .game
                .tech_tree
                .era(at.era())
                .map_or_else(String::new, |era| esc(&era.name));
            let research = match upgrade(tier) {
                Some(tech) => format!(
                    "{} ({}, the {})",
                    esc(&tech.name),
                    cost(&tech.cost),
                    esc(&data.game.tech_tree.age_of_tech(tech).name)
                ),
                None => "From the start".to_owned(),
            };
            let _ = writeln!(
                body,
                "<tr><td class=\"name\">{}</td><td>{era}</td><td>{research}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&at.name),
                at.hp,
                attack_line(at),
                at.armor,
                cost(&at.cost)
            );
        }
        body.push_str("</tbody></table></div>\n");
    }

    let mut signatures = data
        .empires
        .iter()
        .flat_map(|empire| {
            data.game
                .unit_defs
                .signatures(&empire.id)
                .iter()
                .map(move |def| (empire, def))
        })
        .filter(|(_, def)| def.unit_type == unit)
        .peekable();
    if signatures.peek().is_some() {
        body.push_str(r#"<h2 id="signatures">Signature units</h2>
<p>Each replacement applies only at the listed tier. Upgrading this line changes all its troops together.</p>
"#);
        for (empire, def) in signatures {
            let _ = writeln!(
                body,
                r#"<p>{} <strong>{}</strong> · <a href="{}#signature">{}</a><br>{}</p>"#,
                signature_portrait(def),
                esc(&def.name),
                empire_page(empire),
                esc(&empire.name),
                signature_details(def)
            );
        }
    }

    // Who it beats, and who beats it.
    let strong: Vec<String> = def
        .bonus_vs
        .iter()
        .filter(|(_, percent)| **percent > 100)
        .map(|(target, percent)| {
            format!(
                "{} (+{}%)",
                unit_link(data, *target),
                percent.saturating_sub(100)
            )
        })
        .collect();
    let weak: Vec<String> = fighters(data)
        .into_iter()
        .filter_map(|attacker| {
            let percent = data.unit(attacker).bonus_vs.get(&unit)?;
            (*percent > 100).then_some(())?;
            Some(format!(
                "{} (+{}%)",
                unit_link(data, attacker),
                percent.saturating_sub(100)
            ))
        })
        .collect();
    if !strong.is_empty() || !weak.is_empty() {
        body.push_str("<h2 id=\"counters\">Counters</h2>\n<dl class=\"counters-list\">\n");
        if !strong.is_empty() {
            let _ = writeln!(
                body,
                "<dt>Strong against</dt><dd>{}</dd>",
                strong.join(", ")
            );
        }
        if !weak.is_empty() {
            let _ = writeln!(body, "<dt>Weak against</dt><dd>{}</dd>", weak.join(", "));
        }
        body.push_str("</dl>\n");
    }

    // Blow by blow. For aircraft a blow is a bomb, and a unit that can't hit
    // them does nothing to them.
    let _ = write!(
        body,
        "<h2 id=\"combat\">Blow by blow</h2>\n<p>Damage per {one}, and {one}s to kill, each as first trained.</p>\n<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Unit</th>",
        one = if def.flight.is_some() { "bomb" } else { "blow" }
    );
    if def.fights() {
        body.push_str("<th colspan=\"2\">It deals</th>");
    }
    body.push_str("<th colspan=\"2\">It takes</th></tr></thead>\n<tbody>\n");
    let cells = |attacker: &sim::UnitDef, target: UnitType| match dealt(data, attacker, target) {
        Some(damage) => {
            let blow = if attacker.flight.is_some() {
                "bombs"
            } else {
                "blows"
            };
            format!(
                "<td>{damage}</td><td>{} {blow}</td>",
                blows(data.unit(target).hp, damage)
            )
        }
        None => "<td colspan=\"2\" class=\"none\">Can't reach it</td>".to_owned(),
    };
    for other in UnitType::ALL {
        let them = data.unit(other);
        let mut row = format!("<tr><td class=\"name\">{}</td>", unit_link(data, other));
        if def.fights() {
            row.push_str(&cells(def, other));
        }
        if them.fights() {
            row.push_str(&cells(them, unit));
        } else {
            row.push_str("<td colspan=\"2\" class=\"none\">Doesn't fight</td>");
        }
        row.push_str("</tr>\n");
        body.push_str(&row);
    }
    body.push_str("</tbody></table></div>\n");

    if def.fights() {
        let _ = writeln!(
            body,
            "<h3 id=\"buildings\">Against buildings</h3>\n<p>{}% of its attack, less the building's armour. A finished wonder can't be attacked.{}</p>",
            def.vs_buildings,
            if def.flight.is_some() {
                format!(
                    " Bombs never bring a city below {}% of its hit points.",
                    shared::CITY_FLOOR_PERCENT
                )
            } else {
                String::new()
            }
        );
        body.push_str("<div class=\"table-wrap\"><table class=\"stats compact\">\n<thead><tr><th>Building</th><th>Per blow</th><th>Blows to bring down</th></tr></thead>\n<tbody>\n");
        for building in BuildingType::ALL {
            let target = data.building(building);
            if target.is_wonder() {
                continue;
            }
            let dealt = def.damage_to_building(target.armor, 0);
            let _ = writeln!(
                body,
                "<tr><td class=\"name\">{}</td><td>{dealt}</td><td>{}</td></tr>",
                building_link(data, building),
                blows(target.hp, dealt)
            );
        }
        body.push_str("</tbody></table></div>\n");
    }

    if unit_art(unit).1 {
        body.push_str("<h2 id=\"looks\">Looks</h2>\n");
        body.push_str(&culture_gallery(|culture| {
            unit_portrait(
                unit,
                culture,
                &format!("{name}, {}", culture_name(culture)),
                "",
            )
        }));
    }

    body.push_str(&units_navbox(data, unit_page(unit)));
    Page {
        lead: Some(role(unit).to_owned()),
        body,
        ..Page::new(
            name.clone(),
            format!("{name}: cost, stats and counters in Rise of Empires."),
        )
        .under("units.html", "Units")
    }
}

fn units_navbox(data: &Data, current: &str) -> String {
    let links: Vec<(String, String)> = UnitType::ALL
        .into_iter()
        .map(|unit| (unit_page(unit).to_owned(), unit_name(data, unit).to_owned()))
        .collect();
    navbox("Units", "units.html", &links, current)
}

fn culture_gallery(picture: impl Fn(Culture) -> String) -> String {
    gallery(Culture::ALL.map(|culture| (picture(culture), culture_name(culture))))
}

/// Pictures side by side, each with what is said of it.
fn gallery<'a>(pictures: impl IntoIterator<Item = (String, &'a str)>) -> String {
    let mut html = String::from("<div class=\"gallery-row\">\n");
    for (picture, caption) in pictures {
        let _ = writeln!(
            html,
            "<figure>{picture}<figcaption>{}</figcaption></figure>",
            esc(caption)
        );
    }
    html.push_str("</div>\n");
    html
}

// ---------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------

/// Whether it looks the same whoever builds it.
fn looks_alike(data: &Data, building: BuildingType) -> bool {
    data.building(building).is_wonder()
        || building.is_wall()
        || two_ages(building)
        || building == BuildingType::MissileSilo
}

/// Whether it comes with the Industrial Age and looks different in the next
/// one, but not from one culture to another.
fn two_ages(building: BuildingType) -> bool {
    matches!(building, BuildingType::Airfield | BuildingType::AntiAirGun)
}

/// A building's portrait in `culture`'s look, if it has one for each.
fn building_portrait(
    data: &Data,
    building: BuildingType,
    culture: Culture,
    name: &str,
    class: &str,
) -> String {
    if looks_alike(data, building) {
        portrait(building_art(building), name, class)
    } else {
        portrait(&in_culture(building_art(building), culture), name, class)
    }
}

/// What a wonder (or anything else with effects) does for its owner, one
/// line each, its population included.
fn bonus_lines(data: &Data, def: &shared::BuildingDef) -> Vec<String> {
    let mut lines: Vec<String> = def
        .effects
        .iter()
        .filter_map(|effect| effect_line(data, effect))
        .collect();
    if def.is_wonder() && def.population > 0 {
        lines.push(format!("+{} population", def.population));
    }
    lines
}

/// One effect, in a few words. Effects a building can't have (unlocks)
/// have none.
fn effect_line(data: &Data, effect: &Effect) -> Option<String> {
    Some(match effect {
        Effect::FreeUnit {
            unit,
            every_seconds,
        } => format!(
            "A free {} every {} while there is room under the population cap",
            unit_link(data, *unit),
            seconds(every_seconds * super::TICKS_PER_SECOND)
        ),
        Effect::UnitUpgrade { unit, tier } => {
            let from = data.unit(*unit);
            let to = data.game.unit_defs.for_tier(*unit, *tier).unwrap_or(from);
            format!(
                "Every {} you have becomes a {}, and so does every one you train",
                unit_link(data, *unit),
                esc(&to.name)
            )
        }
        Effect::UnlockUnit { .. } | Effect::UnlockBuilding { .. } => return None,
        _ => esc(&effect.describe()?),
    })
}

/// How long a wonder takes with its full crew, as people say it.
fn crew_time(def: &shared::BuildingDef) -> String {
    let crew = def.max_builders.unwrap_or(1).max(1);
    format!(
        "{} with {crew} builders",
        seconds(def.build_ticks.div_ceil(crew))
    )
}

fn category_id(category: BuildingCategory) -> &'static str {
    match category {
        BuildingCategory::Civilian => "civilian",
        BuildingCategory::Military => "military",
        BuildingCategory::Wonder => "wonders",
    }
}

/// Where it may stand, in a few words.
fn placement_line(def: &shared::BuildingDef) -> String {
    let near = match def.placement {
        Placement::Anywhere => None,
        Placement::NearResource {
            resource, radius, ..
        } => Some(match resource {
            shared::ResourceType::Wood => format!("A forest within {} tiles", tiles(radius)),
            shared::ResourceType::Stone => format!("A mountain within {} tiles", tiles(radius)),
            other => format!("{} within {} tiles", resource_name(other), tiles(radius)),
        }),
        Placement::OnDeposit { resource } => Some(match resource {
            shared::ResourceType::Oil => "Right on an oil seep, one to a seep".to_owned(),
            other => format!("Right on a {} deposit, one to a deposit", other.word()),
        }),
        Placement::Coast => Some("On the shore, with open water along one side".to_owned()),
    };
    let area = if def.city_only {
        "Inside a <a href=\"economy.html#borders\">city's</a> borders"
    } else {
        "Inside your <a href=\"economy.html#borders\">borders</a>"
    };
    match near {
        Some(near) => format!("{area}. {near}"),
        None => area.to_owned(),
    }
}

/// Technologies (and ages) researched at a building.
fn researched_at(data: &Data, building: BuildingType) -> Vec<String> {
    let tree = &data.game.tech_tree;
    let mut links = Vec::new();
    if tree
        .ages
        .iter()
        .any(|age| age.researched_at == building && age.order > 1)
    {
        links.push("<a href=\"technologies.html#ages\">Ages</a>".to_owned());
    }
    for tech in &tree.techs {
        if tech.researched_at == building {
            links.push(format!(
                "<a href=\"technologies.html#{}\">{}</a>",
                tech.id,
                esc(&tech.name)
            ));
        }
    }
    links
}

fn storage_line(bundle: &shared::ResourceBundle) -> String {
    if *bundle == shared::ResourceBundle::ZERO {
        String::new()
    } else {
        cost(bundle)
    }
}

/// A building's own notes: what the data alone can't say.
fn building_notes(data: &Data, building: BuildingType) -> Vec<String> {
    match building {
        BuildingType::TownCenter => vec![
            "From the Medieval Age, five distinct local building types make a Large City. From the Industrial Age, nine make a Major City. All sizes use the same lot.".to_owned(),
            format!(
                "Founds a city. Its borders reach {} tiles and its city {} tiles (see <a href=\"economy.html#borders\">Borders and cities</a>).",
                tiles(shared::BORDER_RADIUS),
                tiles(shared::CITY_RADIUS)
            ),
            format!(
                "At most {} at first, more with Civic research.",
                super::base_city_limit()
            ),
            "Brought to nothing, it is <a href=\"combat.html#capture\">captured</a>, not destroyed.".to_owned(),
        ],
        BuildingType::Dockyard => vec![
            format!(
                "Once one is finished, your {} can row across water. See <a href=\"economy.html#water\">Water</a>.",
                super::rules::rowers(data),
            ),
            format!(
                "The {} and the {} are both available from the start. Each has its own upgrades, researched here in the same eras.",
                unit_link(data, UnitType::Warship),
                unit_link(data, UnitType::HeavyWarship),
            ),
            "A Dockyard replaces your walls and gates within its footprint and closes the gap in the wall.".to_owned(),
        ],
        BuildingType::Wall => vec![
            "Laid along your own border by two clicks, a piece a tile, with gates in it: see <a href=\"combat.html#walls\">Walls</a>.".to_owned(),
        ],
        BuildingType::Gate => {
            let gate = data.building(BuildingType::Gate);
            let mut notes = vec![
                "Laid with a wall, never by itself: where a road crosses it, and every so often where there is open land on both sides. Your units walk through; to anyone else it is as shut as the wall. See <a href=\"combat.html#walls\">Walls</a>.".to_owned(),
                "Buy each tier once at any finished gate. It applies to all your gates, including those you build or capture later.".to_owned(),
            ];
            for fitting in &gate.gate_upgrades {
                let attack = fitting.attack;
                let volley = fitting.kind.volley_phrase(attack.arrows);
                let age = fitting
                    .required_age
                    .as_ref()
                    .and_then(|id| data.game.tech_tree.get_age(id))
                    .map(|age| format!(", from the {}", age.name))
                    .unwrap_or_default();
                notes.push(format!(
                    "{} ({}{age}): every {} each gate fires {} of attack {}, {} tiles from its walls.",
                    fitting.kind.label(),
                    cost(&fitting.cost),
                    seconds(attack.cooldown_ticks),
                    volley,
                    attack.attack,
                    tiles(attack.range)
                ));
            }
            notes
        }
        BuildingType::Library => {
            vec!["Advances you to the next age. Research here counts for your whole empire. Finish every level of all four tracks in the Information Age to unlock four independent projects.".to_owned()]
        }
        BuildingType::Granary | BuildingType::LumberMill | BuildingType::Smelter => vec![
            "Its upgrades count for every one of its kind you have, but each city needs its own for the boost."
                .to_owned(),
        ],
        BuildingType::Refinery => vec![
            "Its boost reaches oil wells anywhere on its city's lands, out to the borders, not only in the city: oil seeps lie beyond it.".to_owned(),
            "Its upgrades count for every refinery you have, but each city needs its own for the boost.".to_owned(),
        ],
        BuildingType::LumberCamp | BuildingType::Mine => {
            let each = match data.building(building).work.map_or(1, |w| w.workers_per_node) {
                2 => "two workers each, where there is room for a second beside the first",
                _ => "one worker each",
            };
            vec![format!(
                "When laid it claims the nearest free nodes in reach that a worker can stand beside, {each} (a peak in the middle of a range can't be worked); the nodes it would claim turn red while you place it. Resources never run out."
            )]
        }
        BuildingType::MissileSilo => vec![
            format!("Prepare one nuclear missile for {}. It takes {} seconds. After launch, wait {} seconds before preparing another.", cost(&shared::MISSILE_COST), shared::PREPARE_SECONDS, shared::RELOAD_SECONDS),
            "Choose <b>Target</b>, mark explored ground, then confirm on the silo. Right-click or press <kbd>Esc</kbd> to cancel before launch. See <a href=\"combat.html#missiles\">Nuclear strikes</a>.".to_owned(),
            "The limit is shared across all empires. The last strike ends the match in a draw. A captured or destroyed silo loses its load. A missile already in flight carries on.".to_owned(),
        ],
        BuildingType::Airfield => vec![
            format!(
                "Select it to order its squadrons: raid a place (<kbd>R</kbd>, then click) or keep one covered (<kbd>C</kbd>, then click). See <a href=\"combat.html#aircraft\">Aircraft</a>.",
            ),
            "Destroyed or captured, the squadrons on the ground in it are lost: a captor gets the airfield and no aircraft. Those in the air make for your nearest other airfield with room.".to_owned(),
        ],
        BuildingType::AntiAirGun => vec![
            "Shoots at the nearest aircraft in reach, by itself. Selected, a ring shows how far that is.".to_owned(),
            format!(
                "Soldiers can shoot at aircraft too: {}. So can the {}, at sea. See <a href=\"combat.html#aircraft\">Aircraft</a>.",
                against_aircraft(data),
                ships_against_aircraft(data)
            ),
        ],
        BuildingType::Farm => {
            let _ = data;
            vec!["Its field grows through the seasons while it is worked. Units walk across farms.".to_owned()]
        }
        _ if data.building(building).is_wonder() => {
            let mut notes = vec![
                "A <a href=\"wonders.html\">wonder</a>: one in the whole world. The first empire to finish it keeps it, and everyone else's foundation of it is lost."
                    .to_owned(),
                "Once finished it can't be attacked: it changes hands only with its city.".to_owned(),
            ];
            if !data.building(building).requires.is_empty() {
                notes.push("What it requires is asked once, when you lay its foundation, unless the match was set up without requirements.".to_owned());
            }
            notes
        }
        _ => Vec::new(),
    }
}

/// The rare resources: how merchants hold them, and each one's bonus.
fn rares_page(data: &Data) -> Page {
    let merchant = data.unit(UnitType::Merchant);
    let market = &data.building(BuildingType::Market).name;
    let mut body = String::from("<p>Rare resources lie in sites over the map: a herd of horses, a salt pan, a vein of copper, a grove of silk trees. While one of your merchants is camped at a site, you hold its rare, and its bonus counts for your whole empire.</p>\n<ul>\n");
    for line in [
        format!(
            "Train a <a href=\"{page}\">merchant</a> at a {market} ({cost}), select it and right-click a site. Up to {spots} empires can share a site, one merchant each. Your merchant reserves a place when it sets out and takes {deploy} seconds to set up camp on arrival.",
            page = unit_page(UnitType::Merchant),
            market = esc(market),
            cost = cost(&merchant.cost),
            spots = shared::MERCHANT_SPOTS,
            deploy = shared::DEPLOY_SECONDS,
        ),
        "You can work several sites of the same rare. Each pays income, but the bonus counts once.".to_owned(),
        format!(
            "Each merchant camped brings in a little of its rare's resource every minute. Inside your own borders it brings {}% more, and a {} of your taxation's percent on top.",
            shared::OWN_LAND_PERCENT,
            match shared::TAX_SHARE_DIVISOR {
                2 => "half",
                3 => "third",
                4 => "quarter",
                _ => "share",
            }
        ),
        "A site shows as an unmarked outcrop until you reach the age that reveals its rare, and your merchants can't camp there before.".to_owned(),
        "Every start has two rares near it, one of the first age and one of the second; more lie over the map. Nothing can be built on a site.".to_owned(),
        "Give a merchant any other order and it packs up at once. Merchants never fight: kill an enemy's merchants and their rare goes with them.".to_owned(),
    ] {
        let _ = writeln!(body, "<li>{line}</li>");
    }
    body.push_str("</ul>\n");
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Rare</th><th>Shows from</th><th>Each merchant brings</th><th>Bonus</th></tr></thead>\n<tbody>\n");
    for rare in shared::Rare::ALL {
        let Some(def) = data.game.rares.get(rare) else {
            continue;
        };
        let age = data
            .game
            .tech_tree
            .get_age(&def.revealed_in)
            .map_or(def.revealed_in.as_str(), |age| age.name.as_str());
        let bonus: Vec<String> = def
            .effects
            .iter()
            .filter_map(|effect| effect.describe())
            .map(|text| esc(&text))
            .collect();
        let _ = writeln!(
            body,
            "<tr id=\"{id}\"><td class=\"name\">{icon}{name}</td><td>{age}</td><td>{amount} {resource} a minute</td><td>{bonus}</td></tr>",
            id = rare.art(),
            icon = plain_portrait(rare.art(), "", "icon"),
            name = esc(&def.name),
            age = esc(age),
            amount = def.per_minute,
            resource = resource_name(def.resource),
            bonus = bonus.join("<br>"),
        );
    }
    body.push_str("</tbody></table></div>\n");
    Page {
        body,
        ..Page::new(
            "Rare resources",
            "Rare resources in Rise of Empires: what each gives, and how merchants hold them.",
        )
    }
}

/// The goals: how they are reached and paid, and each one.
fn goals_page(data: &Data) -> Page {
    let mut body = String::from("<p>A match has goals to work toward: found three cities, open a trade road, raise a castle. The moment you have everything a goal asks, it pays you its reward, once.</p>\n<ul>\n");
    for line in [
        "What a goal asks is counted as a building's requirements are: buildings standing finished, units alive wherever they are.".to_owned(),
        "Resources a goal pays arrive in full, even past what your stores hold. Units it gives step out of your capital, even past your population cap.".to_owned(),
        "A <strong>race</strong> pays only the first to reach it, and is closed to everyone else after; players who reach it at the same moment share it. Every other goal pays each player who reaches it.".to_owned(),
        format!(
            "The game looks for goals reached every {}.",
            match shared::GOAL_CHECK_SECONDS {
                1 => "second".to_owned(),
                seconds => format!("{seconds} seconds"),
            }
        ),
        format!(
            "The goals panel lists them with how far along you are: click the flag in the top right corner of the screen, or press {}. Computer opponents are paid for the goals they reach too.",
            "G"
        ),
        format!(
            "Up to {} goals, or buildings' requirements, can be pinned to keep their checklists on screen: Pin, beside a goal in the panel, or a right click on a building's button on the build menu while it still lacks something. A pin goes by itself once it is met.",
            3
        ),
        "Goals are on unless switched off on the match settings screen or in the lobby. The tutorial has none.".to_owned(),
    ] {
        let _ = writeln!(body, "<li>{line}</li>");
    }
    body.push_str("</ul>\n");
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Goal</th><th>Asks for</th><th>Reward</th><th>Race</th></tr></thead>\n<tbody>\n");
    for goal in &data.game.goals {
        let asks: Vec<String> = goal
            .requires
            .iter()
            .map(|requirement| {
                let text = esc(&requirement.describe());
                match requirement.building() {
                    Some(building) => format!("<a href=\"{}\">{text}</a>", building_page(building)),
                    None => text,
                }
            })
            .collect();
        let _ = writeln!(
            body,
            "<tr id=\"{id}\"><td class=\"name\">{name}</td><td>{asks}</td><td>{reward}</td><td>{race}</td></tr>",
            id = esc(&goal.id.replace('_', "-")),
            name = esc(&goal.name),
            asks = asks.join("<br>"),
            reward = esc(&goal.reward.describe()),
            race = if goal.race { "Yes" } else { "" },
        );
    }
    body.push_str("</tbody></table></div>\n");
    Page {
        body,
        ..Page::new(
            "Goals",
            "Goals in Rise of Empires: what to work toward in a match, and what each pays.",
        )
    }
}

/// What a building requires of whoever lays it (`requires` in
/// `buildings.roe`), a line each, linked to the building it asks for.
fn requirement_lines(def: &shared::BuildingDef) -> Vec<String> {
    def.requires
        .iter()
        .map(|requirement| {
            let text = esc(&requirement.describe());
            match requirement.building() {
                Some(building) => format!("<a href=\"{}\">{text}</a>", building_page(building)),
                None => text,
            }
        })
        .collect()
}

/// The wonders: their rules, and each one's price and bonus.
fn wonders_page(data: &Data) -> Page {
    let wonders: Vec<BuildingType> = BuildingType::ALL
        .into_iter()
        .filter(|&b| data.building(b).is_wonder())
        .collect();
    let crew = wonders
        .iter()
        .filter_map(|&b| data.building(b).max_builders)
        .max()
        .unwrap_or(1);
    let mut body = format!(
        "<p>Wonders are huge buildings, {n}×{n} tiles, each with a bonus of its own. Any empire may build any of them, but there is only one of each in the whole world.</p>\n",
        n = data.building(wonders[0]).footprint
    );
    body.push_str("<ul>\n");
    for line in [
        "Lay one inside a city, once you have reached its age. Each city holds one wonder, finished or still going up, so more wonders take more cities. You may have one foundation of each wonder at a time.".to_owned(),
        "Some wonders require something more of you, listed with their age below: buildings standing finished, a building in several of your cities, an army. It is asked once, when you lay the foundation; what you lose afterwards neither stops the work nor takes the wonder away. The wonder's tile on the build menu ticks off what you have. A match can be set up without requirements.".to_owned(),
        format!("They cost a great deal and take long to build: at most {crew} builders count at once, and more add nothing."),
        "Everyone is told when a wonder is begun, and when it is finished.".to_owned(),
        "If two empires build the same wonder, the first to finish keeps it. The others' foundations are lost, with nothing paid back. Cancel yours before that and you get back what was not built. Once it stands, nobody else may lay it.".to_owned(),
        "A finished wonder shows through the fog of war to everyone: the building and the land right round it.".to_owned(),
        "A finished wonder can't be attacked. It changes hands only with the city it stands in, and its bonus goes to the new owner once the city has <a href=\"combat.html#capture\">assimilated</a>. Its foundation can be attacked like any building.".to_owned(),
    ] {
        let _ = writeln!(body, "<li>{line}</li>");
    }
    body.push_str("</ul>\n");
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Wonder</th><th>Needs</th><th>Cost</th><th>Build time</th><th>Bonus</th></tr></thead>\n<tbody>\n");
    for &building in &wonders {
        let def = data.building(building);
        let age = def
            .required_age
            .as_deref()
            .map(|age| age_name(data, age))
            .unwrap_or_default();
        // Its age, then what it requires, a line each.
        let needs: Vec<String> = std::iter::once(esc(&age))
            .filter(|age| !age.is_empty())
            .chain(requirement_lines(def))
            .collect();
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{icon}{link}</td><td>{needs}</td><td>{cost}</td><td>{time}</td><td class=\"does\">{bonus}</td></tr>",
            icon = building_portrait(data, building, Culture::European, "", "icon"),
            link = building_link(data, building),
            needs = needs.join("<br>"),
            cost = cost(&def.cost),
            time = crew_time(def),
            bonus = bonus_lines(data, def).join("<br>"),
        );
    }
    body.push_str("</tbody></table></div>\n");
    body.push_str("<p class=\"note\">A bonus lasts while its owner holds the wonder.</p>\n");
    Page {
        body,
        ..Page::new(
            "Wonders",
            "The wonders of Rise of Empires: their rules, prices and bonuses.",
        )
        .under("buildings.html", "Buildings")
    }
}

fn buildings_index(data: &Data) -> Page {
    let mut body = String::from(
        "<p>Citizens build everything. More builders build faster: each adds as much as the first. The build menu groups buildings by type: pick a type, then a building.</p>\n",
    );
    for category in BuildingCategory::ALL {
        let _ = writeln!(
            body,
            "<h2 id=\"{}\">{}</h2>",
            category_id(category),
            category.name()
        );
        if category == BuildingCategory::Wonder {
            body.push_str("<p>One of each in the whole world, each with a bonus of its own. See <a href=\"wonders.html\">Wonders</a>.</p>\n");
        }
        body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Building</th><th>Cost</th><th>Build time</th><th>HP</th><th>Size</th><th>Does</th></tr></thead>\n<tbody>\n");
        for building in BuildingType::ALL {
            let def = data.building(building);
            if def.category != category {
                continue;
            }
            let _ = writeln!(
                body,
                "<tr><td class=\"name\">{icon}{link}</td><td>{cost}</td><td>{time}</td><td>{hp}</td><td>{n}×{n}</td><td class=\"does\">{does}</td></tr>",
                icon = building_portrait(data, building, Culture::European, "", "icon"),
                link = building_link(data, building),
                cost = cost(&def.cost),
                time = seconds(def.build_ticks),
                hp = def.hp,
                n = def.footprint,
                does = esc(&def.description),
            );
        }
        body.push_str("</tbody></table></div>\n");
    }
    body.push_str("<p class=\"note\">Build times are for one builder.</p>\n");
    Page {
        body,
        ..Page::new(
            "Buildings",
            "Every building in Rise of Empires: costs, build times and what each does.",
        )
    }
}

fn building_article(data: &Data, building: BuildingType) -> Page {
    let def = data.building(building);
    let name = def.name.clone();
    let trains: Vec<String> = def
        .trains
        .iter()
        .map(|unit| unit_link(data, *unit))
        .collect();
    let researches = researched_at(data, building);
    let limit = def
        .per_city
        .map(|n| format!("{n} per city"))
        .unwrap_or_default();
    let work = def.work.as_ref().map_or(String::new(), |work| {
        let who = if work.workers == UnitType::Citizen {
            "workers".to_owned()
        } else {
            format!("{}s", esc(&unit_name(data, work.workers).to_lowercase()))
        };
        format!(
            "Up to {} {who}, {} {} a minute each",
            work.slots * work.workers_per_node,
            work.per_minute,
            work.resource.word()
        )
    });
    let first_load = def.work.as_ref().map_or(String::new(), |work| {
        if work.on_completion > 0 {
            format!("{} {}", work.on_completion, work.resource.word())
        } else {
            String::new()
        }
    });
    let boost = def.boost.as_ref().map_or(String::new(), |boost| {
        let of = match boost.resource {
            shared::ResourceType::Food => "farms",
            shared::ResourceType::Wood => "lumber camps",
            shared::ResourceType::Stone => "mines",
            shared::ResourceType::Oil => "oil wells",
            _ => "workplaces",
        };
        let area = if boost.lands {
            "anywhere on its city's lands"
        } else {
            "in its city"
        };
        format!("+{}% from {of} {area}", boost.percent)
    });
    let age = def
        .required_age
        .as_deref()
        .map(|age| {
            format!(
                "<a href=\"technologies.html#{age}\">{}</a>",
                esc(&age_name(data, age))
            )
        })
        .unwrap_or_default();
    let builders = def
        .max_builders
        .map(|most| format!("At most {most} count at once"))
        .unwrap_or_default();
    let unlocked_by = def
        .unlocked_by
        .as_deref()
        .and_then(|id| data.game.tech_tree.get_tech(id))
        .map_or(String::new(), |tech| {
            format!(
                "<a href=\"technologies.html#{}\">{}</a> research",
                tech.id,
                esc(&tech.name)
            )
        });
    // A castle's arrows, garrison and border.
    let arrows = def.attack.as_ref().map_or(String::new(), |attack| {
        format!(
            "{} arrows of {} attack every {}, within {} tiles of its walls; \
             +{} per soldier inside, up to {}",
            attack.arrows,
            attack.attack,
            seconds(attack.cooldown_ticks),
            tiles(attack.range),
            attack.per_soldier,
            attack.max_arrows
        )
    });
    // Guns against aircraft, as each age has them.
    let guns: Vec<String> = def
        .anti_air
        .iter()
        .map(|guns| {
            let from = guns.from_age.as_deref().map_or_else(String::new, |age| {
                format!(" from the {}", esc(&age_name(data, age)))
            });
            format!(
                "{} attack{from}, every {}, within {} tiles of its walls",
                guns.attack,
                seconds(guns.cooldown_ticks),
                tiles(guns.range)
            )
        })
        .collect();
    let squadrons = match def.squadrons {
        0 => String::new(),
        most => format!("Home to {most}, in the air or not"),
    };
    let garrison = def.garrison.as_ref().map_or(String::new(), |garrison| {
        let units: Vec<String> = garrison
            .units
            .iter()
            .map(|unit| unit_link(data, *unit))
            .collect();
        format!("Up to {}: {}", garrison.capacity, units.join(", "))
    });
    let border = if building == BuildingType::Castle {
        format!(
            "In a city district, extends the whole border by {} tiles. On the frontier, claims nearby neutral ground up to {} tiles beyond the border",
            def.border_push, shared::FRONTIER_PUSH
        )
    } else if def.border_push > 0 {
        format!(
            "Inside a city district, extends the national border by {} tiles",
            def.border_push
        )
    } else {
        String::new()
    };
    let rows = [
        (
            "Type",
            format!(
                "<a href=\"buildings.html#{}\">{}</a>",
                category_id(def.category),
                def.category.name()
            ),
        ),
        ("Needs", age),
        ("Unlocked by", unlocked_by),
        ("Requires", requirement_lines(def).join("<br>")),
        ("Cost", cost(&def.cost)),
        ("Build time", seconds(def.build_ticks)),
        ("Builders", builders),
        ("Bonus", bonus_lines(data, def).join("<br>")),
        ("Hit points", def.hp.to_string()),
        ("Armour", def.armor.to_string()),
        ("Arrows", arrows),
        ("Against aircraft", guns.join("<br>")),
        ("Squadrons", squadrons),
        ("Garrison", garrison),
        ("Border", border),
        ("Size", format!("{n}×{n} tiles", n = def.footprint)),
        ("Sight", format!("{} tiles", tiles(def.sight))),
        ("Placement", placement_line(def)),
        ("Limit", limit),
        ("Work", work),
        ("First load", first_load),
        ("Boost", boost),
        ("Stores", storage_line(&def.storage)),
        ("Trains", trains.join(", ")),
        ("Researches", researches.join(", ")),
    ];
    let mut body = infobox(
        &building_portrait(data, building, Culture::European, &name, "large"),
        &rows,
    );
    let notes = building_notes(data, building);
    if !notes.is_empty() {
        body.push_str("<ul class=\"notes\">\n");
        for note in notes {
            let _ = writeln!(body, "<li>{note}</li>");
        }
        body.push_str("</ul>\n");
    }

    if def.researches {
        let tree = &data.game.tech_tree;
        let techs: Vec<&sim::TechDef> = tree
            .techs
            .iter()
            .filter(|tech| tech.researched_at == building)
            .collect();
        if !techs.is_empty() {
            body.push_str("<h2 id=\"research\">Research</h2>\n");
            body.push_str(&tech_table(data, &techs));
        }
    }

    if two_ages(building) {
        body.push_str("<h2 id=\"looks\">Looks</h2>\n");
        let art = building_art(building);
        body.push_str(&gallery([("", "Industrial"), ("_modern", "Modern")].map(
            |(look, age)| {
                let alt = format!("{name}, {age} Age");
                let art = format!("{art}{look}");
                (portrait(&art, &alt, ""), age)
            },
        )));
    } else if !looks_alike(data, building) {
        body.push_str("<h2 id=\"looks\">Looks</h2>\n");
        body.push_str(&culture_gallery(|culture| {
            building_portrait(
                data,
                building,
                culture,
                &format!("{name}, {}", culture_name(culture)),
                "",
            )
        }));
    }

    let links: Vec<(String, String)> = BuildingType::ALL
        .into_iter()
        .map(|b| (building_page(b).to_owned(), data.building(b).name.clone()))
        .collect();
    body.push_str(&navbox(
        "Buildings",
        "buildings.html",
        &links,
        building_page(building),
    ));
    Page {
        lead: Some(format!("{}.", def.description)),
        body,
        ..Page::new(
            name.clone(),
            format!("{name}: cost, build time and what it does in Rise of Empires."),
        )
        .under("buildings.html", "Buildings")
    }
}

// ---------------------------------------------------------------------------
// Ages and technologies
// ---------------------------------------------------------------------------

fn age_name(data: &Data, id: &str) -> String {
    data.game
        .tech_tree
        .get_age(id)
        .map_or_else(|| id.to_owned(), |age| age.name.clone())
}

/// A tech's description, less what its row already says: the "Military I: "
/// in front of a library level, and the "Every granary you have gets it"
/// after a city upgrade (the section says that once).
fn effect_text(tech: &sim::TechDef) -> String {
    let mut text = tech.description.as_str();
    if let Some((head, rest)) = text.split_once(": ") {
        // "Military IV: ..." loses its line and level.
        let level = head.rsplit_once(' ').map_or("", |(_, level)| level);
        if (1..=12).any(|n| roman(n) == level) {
            text = rest;
        }
    }
    if let Some((effect, _)) = text.split_once(". Every ") {
        text = effect;
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// ". Unlocks the granary, lumber mill and smelter.", with links, for a tech
/// that unlocks buildings; nothing otherwise.
fn unlocks_text(data: &Data, tech: &str) -> String {
    let links: Vec<String> = data
        .game
        .unlocked_by(tech)
        .iter()
        .map(|def| {
            format!(
                "<a href=\"{}\">{}</a>",
                building_page(def.building_type),
                esc(&def.name.to_lowercase())
            )
        })
        .collect();
    match links.as_slice() {
        [] => String::new(),
        [one] => format!(". Unlocks the {one}."),
        [rest @ .., last] => format!(". Unlocks the {} and {last}.", rest.join(", ")),
    }
}

fn tech_table(data: &Data, techs: &[&sim::TechDef]) -> String {
    let mut html = String::from("<div class=\"table-wrap\"><table class=\"stats techs\">\n<thead><tr><th>Technology</th><th>Effect</th><th>Cost</th><th>Time</th><th>Needs</th></tr></thead>\n<tbody>\n");
    for tech in techs {
        let mut needs: Vec<String> = Vec::new();
        if let Some(age) = &tech.required_age {
            needs.push(esc(&age_name(data, age)));
        }
        if tech.project().is_some() {
            needs.push("all four Library tracks complete".to_owned());
        }
        for required in &tech.requires {
            if let Some(other) = data.game.tech_tree.get_tech(required) {
                needs.push(format!(
                    "<a href=\"technologies.html#{}\">{}</a>",
                    other.id,
                    esc(&other.name)
                ));
            }
        }
        let _ = writeln!(
            html,
            "<tr><td class=\"name\"><a href=\"technologies.html#{id}\">{name}</a></td><td>{effect}</td><td>{cost}</td><td>{time}</td><td>{needs}</td></tr>",
            id = tech.id,
            name = esc(&tech.name),
            effect = esc(&effect_text(tech)) + &unlocks_text(data, &tech.id),
            cost = cost(&tech.cost),
            time = seconds(tech.research_time_ticks),
            needs = if needs.is_empty() { "—".to_owned() } else { needs.join(", ") },
        );
    }
    html.push_str("</tbody></table></div>\n");
    html
}

/// A small count in words ("eight"), or in figures past twelve.
fn number_word(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |word| (*word).to_owned())
}

fn capitalised(text: String) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `n` in Roman numerals (up to 39).
fn roman(n: usize) -> String {
    let mut out = "X".repeat(n / 10);
    out.push_str(["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"][n % 10]);
    out
}

/// The lines, in the order the library's card shows them, then the city
/// buildings' upgrade lines.
const LINES: [(&str, &str); 8] = [
    ("military", "Military"),
    ("civic", "Civic"),
    ("commerce", "Commerce"),
    ("science", "Science"),
    ("granary", "Granary"),
    ("lumber_mill", "Lumber Mill"),
    ("smelter", "Smelter"),
    ("refinery", "Refinery"),
];

fn technologies(data: &Data) -> Page {
    let tree = &data.game.tech_tree;
    let mut body = String::from(
        "<p>Ages and the Library's research count for your whole empire. Prices here are before <a href=\"#science\">Science</a> discounts.</p>\n",
    );
    let _ = writeln!(
        body,
        "<p>A building works on one order at a time. Research-only buildings hold up to {} orders. Buildings that train units hold up to {} orders, including the active order and any upgrades. Research goes to the building of that kind with the shortest queue, and an idle building takes research waiting in another. Two libraries can research two things at once.</p>",
        number_word(shared::RESEARCH_QUEUE_SIZE),
        number_word(shared::PRODUCTION_QUEUE_SIZE)
    );

    let _ = writeln!(
        body,
        "<h2 id=\"ages\">Ages</h2>\n<p>{} ages, advanced one after another at a <a href=\"library.html\">Library</a>. Only the current level of each track counts toward advancement. Each new age raises the population cap and storage and opens the next level of every Library track. Every {} ages make an era, which changes how your buildings, soldiers and roads look and opens your soldiers' next upgrades.</p>",
        capitalised(number_word(tree.ages.len())),
        number_word(tree.ages.len() / tree.eras.len().max(1))
    );
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Age</th><th>Era</th><th>Cost</th><th>Time</th><th>Needs</th><th>Population cap</th><th>Storage</th></tr></thead>\n<tbody>\n");
    let mut ages: Vec<&sim::AgeDef> = tree.ages.iter().collect();
    ages.sort_by_key(|age| age.order);
    let mut storage = 0;
    for age in ages {
        let (price, time) = if age.order == 1 {
            ("Where everyone starts".to_owned(), "—".to_owned())
        } else {
            (cost(&age.cost), seconds(age.advance_time_ticks))
        };
        let needs = match tree.age_before(age) {
            Some(before) if age.needs_research > 0 => format!(
                "{} of {} {} tracks",
                age.needs_research,
                tree.library_tracks_in(&before.id).count(),
                esc(&before.name)
            ),
            _ => "—".to_owned(),
        };
        storage += age
            .effects
            .iter()
            .map(|effect| match effect {
                Effect::StorageBonus { amount } => *amount,
                _ => 0,
            })
            .sum::<u32>();
        let era = tree
            .era(age.era)
            .map_or_else(String::new, |era| esc(&era.name));
        let _ = writeln!(
            body,
            "<tr><td class=\"name\" id=\"{}\">{}</td><td>{era}</td><td>{price}</td><td>{time}</td><td>{needs}</td><td>{}</td><td>{}</td></tr>",
            age.id,
            esc(&age.name),
            age.population_cap,
            if storage == 0 { "—".to_owned() } else { format!("+{storage} of each") }
        );
    }
    body.push_str("</tbody></table></div>\n");

    // The library's lines as the tree in the game shows them: a row per
    // line, a column per level.
    let levels = line_levels(data, LINES[0].0).len();
    let _ = writeln!(
        body,
        "<h2 id=\"library\">Library research</h2>\n<p>Each of the four tracks has one level per age. You can return to a skipped track later. Finish its earlier levels in order to catch up. In the game the library shows the next level of each, and its Tree button opens them all.</p>"
    );
    body.push_str(
        "<div class=\"table-wrap\"><table class=\"tech-grid\">\n<thead><tr><th>Line</th>",
    );
    for level in 1..=levels {
        let _ = write!(body, "<th>{}</th>", roman(level));
    }
    body.push_str("</tr></thead>\n<tbody>\n");
    for (line, label) in &LINES[..4] {
        let _ = write!(body, "<tr><th scope=\"row\" id=\"{line}\">{label}</th>");
        for tech in line_levels(data, line) {
            let _ = write!(
                body,
                "<td id=\"{id}\"><strong>{name}</strong><span class=\"effect\">{effect}</span><span class=\"price\">{cost} · {time}</span></td>",
                id = tech.id,
                name = esc(&tech.name),
                effect = esc(&effect_text(tech)) + &unlocks_text(data, &tech.id),
                cost = cost(&tech.cost),
                time = seconds(tech.research_time_ticks),
            );
        }
        body.push_str("</tr>\n");
    }
    body.push_str("</tbody></table></div>\n");

    let projects: Vec<_> = tree
        .techs
        .iter()
        .filter(|tech| tech.project().is_some())
        .collect();
    body.push_str("<h2 id=\"projects\">Library projects</h2>\n<p>In the Information Age, finish every level of Military, Civic, Commerce and Science, including any you skipped. A queued level counts only when it finishes. Upgrades at other buildings are optional. The four projects then replace the tracks on the Library card. Research each once in any order. Science discounts apply to both cost and time.</p>\n");
    for tech in &projects {
        let _ = write!(body, "<span id=\"{}\"></span>", tech.id);
    }
    body.push_str(&tech_table(data, &projects));

    let improvements: Vec<_> = tree
        .techs
        .iter()
        .filter(|tech| tech.researched_at == BuildingType::TownCenter)
        .collect();
    if !improvements.is_empty() {
        let _ = writeln!(body,
            "<h2 id=\"other\">City improvements</h2>\n<p>Research these optional improvements at any city, starting with the {}. They share the citizen training queue and benefit your whole empire. They give no credit toward the next age.</p>",
            building_link(data, BuildingType::TownCenter)
        );
        for tech in &improvements {
            let _ = write!(body, "<span id=\"{}\"></span>", tech.id);
        }
        body.push_str(&tech_table(data, &improvements));
    }

    body.push_str("<h2 id=\"upgrades\">City upgrades</h2>\n<p>Each level raises the boost of every granary, lumber mill, smelter or refinery you have.</p>\n");
    for (line, label) in &LINES[4..] {
        let building = match *line {
            "granary" => BuildingType::Granary,
            "lumber_mill" => BuildingType::LumberMill,
            "refinery" => BuildingType::Refinery,
            _ => BuildingType::Smelter,
        };
        let _ = writeln!(
            body,
            "<h3 id=\"{line}\">{label}</h3>\n<p>At the {}.</p>",
            building_link(data, building)
        );
        let levels = line_levels(data, line);
        for tech in &levels {
            let _ = write!(body, "<span id=\"{}\"></span>", tech.id);
        }
        body.push_str(&tech_table(data, &levels));
    }
    // The temple's lines.
    let _ = writeln!(
        body,
        "<h2 id=\"temple\">Temple research</h2>\n<p>At the {}. Each level adds to the ones before; see <a href=\"combat.html#temples\">temples</a>.</p>",
        building_link(data, BuildingType::Temple)
    );
    for (line, label) in [("religion", "Religion"), ("taxation", "Taxation")] {
        let _ = writeln!(body, "<h3 id=\"{line}\">{label}</h3>");
        let levels = line_levels(data, line);
        for tech in &levels {
            let _ = write!(body, "<span id=\"{}\"></span>", tech.id);
        }
        body.push_str(&tech_table(data, &levels));
    }
    // Unit upgrades, an era each, at the buildings that train them.
    body.push_str("<h2 id=\"soldiers\">Unit upgrades</h2>\n<p>One each era for every line of soldiers, scouts, siege engines and warships, and for aircraft from the era they open in, researched where they are trained. Every one you have takes the new tier at once.</p>\n");
    for unit in UnitType::ALL {
        let upgrades: Vec<&sim::TechDef> = tree
            .techs
            .iter()
            .filter(|tech| {
                tech.effects.iter().any(
                    |effect| matches!(effect, Effect::UnitUpgrade { unit: u, .. } if *u == unit),
                )
            })
            .collect();
        let Some(first) = upgrades.first() else {
            continue;
        };
        let line = first.line.as_deref().unwrap_or(&first.id);
        let _ = writeln!(
            body,
            "<h3 id=\"{line}\">{}</h3>\n<p>At the {}.</p>",
            unit_link(data, unit),
            building_link(data, first.researched_at)
        );
        for tech in &upgrades {
            let _ = write!(body, "<span id=\"{}\"></span>", tech.id);
        }
        body.push_str(&tech_table(data, &upgrades));
    }
    Page {
        body,
        ..Page::new(
            "Ages and technologies",
            "Every age and technology in Rise of Empires, with costs and effects.",
        )
    }
}

fn line_levels<'a>(data: &'a Data, line: &str) -> Vec<&'a sim::TechDef> {
    let mut levels: Vec<&sim::TechDef> = data
        .game
        .tech_tree
        .techs
        .iter()
        .filter(|tech| tech.line.as_deref() == Some(line))
        .collect();
    // Each level requires the one before: order by how deep that goes.
    levels.sort_by_key(|tech| depth(data, tech));
    levels
}

fn depth(data: &Data, tech: &sim::TechDef) -> usize {
    tech.requires
        .iter()
        .filter_map(|id| data.game.tech_tree.get_tech(id))
        .map(|before| depth(data, before) + 1)
        .max()
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Empires
// ---------------------------------------------------------------------------

fn leader_portrait(leader: &shared::LeaderDef, class: &str) -> String {
    plain_portrait(&format!("leader_{}", leader.id.0), &leader.name, class)
}

/// What an empire gives its players: its bonuses, and what it adds to
/// their starting stock.
fn empire_bonuses(empire: &shared::EmpireDef) -> Vec<String> {
    let mut lines: Vec<String> = empire
        .effects
        .iter()
        .filter_map(Effect::describe)
        .map(|line| esc(&line))
        .collect();
    let extra: Vec<String> = ResourceType::ALL
        .into_iter()
        .filter(|&resource| empire.starting_resources.get(resource) > 0)
        .map(|resource| {
            format!(
                "{} {}",
                empire.starting_resources.get(resource),
                resource.word()
            )
        })
        .collect();
    if !extra.is_empty() {
        lines.push(format!("Starts with {} more", extra.join(" and ")));
    }
    lines
}

/// What a leader gives on top of their empire's bonuses.
fn leader_bonuses(leader: &shared::LeaderDef) -> Vec<String> {
    leader
        .effects
        .iter()
        .filter_map(Effect::describe)
        .map(|line| esc(&line))
        .collect()
}

/// The style that suits a computer opponent under `leader` best, or the
/// styles, if several suit equally.
pub(super) fn styles_of(
    data: &Data,
    empire: &shared::EmpireDef,
    leader: &shared::LeaderDef,
) -> Vec<Strategy> {
    let ruler = shared::Ruler {
        empire: empire.id.clone(),
        leader: leader.id.clone(),
    };
    Strategy::suiting(&ruler, &data.game.empires)
}

/// "an Expansionist", "a Merchant or a Warmonger".
pub(super) fn a_style(styles: &[Strategy]) -> String {
    let names: Vec<String> = styles
        .iter()
        .map(|style| {
            let name = style.label();
            let article = match name.starts_with(['A', 'E', 'I', 'O', 'U']) {
                true => "an",
                false => "a",
            };
            format!("{article} {name}")
        })
        .collect();
    names.join(" or ")
}

/// The same tier, research, numbers and tradeoff the player sees in game.
fn signature_details(def: &sim::UnitDef) -> String {
    esc(&def.signature.as_ref().expect("a signature unit").detail).replace('\n', "<br>")
}

fn signature_portrait(def: &sim::UnitDef) -> String {
    let signature = def.signature.as_ref().expect("a signature unit");
    portrait(signature.art.key(), "", "icon")
}

fn empires_index(data: &Data) -> Page {
    let mut body = String::from(
        "<p>An empire sets the look of your buildings and citizens and your cities' names, and gives you bonuses for the whole match; the leader you choose gives two more, or three. Computer opponents have their empire's and leader's bonuses too.</p>\n<div class=\"empire-cards\">\n",
    );
    for empire in &data.empires {
        let leaders: String = empire
            .leaders
            .iter()
            .map(|leader| leader_portrait(leader, "medallion"))
            .collect();
        let names: Vec<String> = empire.leaders.iter().map(|l| esc(&l.name)).collect();
        let _ = writeln!(
            body,
            "<a class=\"empire-card\" href=\"{page}\"><span class=\"medallions\">{leaders}</span><span class=\"card-title\">{name}</span><span class=\"card-sub\">{culture} · {names}</span></a>",
            page = empire_page(empire),
            name = esc(&empire.name),
            culture = culture_name(empire.culture),
            names = names.join(", "),
        );
    }
    body.push_str("</div>\n");

    body.push_str(r#"<h2 id="signatures">Signature units</h2>
<p>Each empire has an earlier signature unit and a Modern Age one. A gold diamond marks their portraits. Use the usual building and command. Tier 1 is available from the start. For later tiers, research the listed upgrade once its age opens. Advancing the age alone leaves your troops as they are.</p>
<p>Research changes every unit in that line. When the two signatures belong to different lines you can keep both in the field. For example, the British can research Tanks while keeping their archers at tier 2. Counters and leader bonuses still apply. A player without an empire keeps the ordinary units. There are 20 ticks in a second.</p>
<div class="table-wrap"><table class="stats signatures"><thead><tr><th>Empire</th><th>Unit</th><th>What changes</th></tr></thead><tbody>
"#);
    for empire in &data.empires {
        for def in data.game.unit_defs.signatures(&empire.id) {
            let _ = writeln!(
                body,
                r#"<tr><td class="name"><a href="{}#signature">{}</a></td><td>{} <a href="{}#signatures">{}</a></td><td class="does">{}</td></tr>"#,
                empire_page(empire),
                esc(&empire.name),
                signature_portrait(def),
                unit_page(def.unit_type),
                esc(&def.name),
                signature_details(def)
            );
        }
    }
    body.push_str("</tbody></table></div>\n");

    body.push_str("<h2 id=\"bonuses\">Bonuses</h2>\n<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Empire</th><th>Bonuses</th><th>Leaders</th></tr></thead>\n<tbody>\n");
    for empire in &data.empires {
        let leaders: Vec<String> = empire
            .leaders
            .iter()
            .map(|leader| {
                format!(
                    "<strong>{}</strong>: {}",
                    esc(&leader.name),
                    leader_bonuses(leader).join("; ")
                )
            })
            .collect();
        let _ = writeln!(
            body,
            "<tr><td class=\"name\"><a href=\"{}\">{}</a></td><td class=\"does\">{}</td><td class=\"does\">{}</td></tr>",
            empire_page(empire),
            esc(&empire.name),
            empire_bonuses(empire).join("<br>"),
            leaders.join("<br>")
        );
    }
    body.push_str("</tbody></table></div>\n");

    body.push_str("<h2 id=\"cultures\">Cultures</h2>\n<p>Empires of one culture share their buildings' and citizens' look.</p>\n<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Culture</th><th>Empires</th><th>Small City</th></tr></thead>\n<tbody>\n");
    for culture in Culture::ALL {
        let members: Vec<String> = data
            .empires
            .iter()
            .filter(|e| e.culture == culture)
            .map(|e| format!("<a href=\"{}\">{}</a>", empire_page(e), esc(&e.name)))
            .collect();
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{}</td><td>{}</td><td>{}</td></tr>",
            culture_name(culture),
            members.join(", "),
            building_portrait(data, BuildingType::TownCenter, culture, "", "icon wide")
        );
    }
    body.push_str("</tbody></table></div>\n");
    Page {
        body,
        ..Page::new(
            "Empires",
            "The empires of Rise of Empires and their leaders.",
        )
    }
}

fn empire_article(data: &Data, empire: &shared::EmpireDef) -> Page {
    let leaders: Vec<String> = empire.leaders.iter().map(|l| esc(&l.name)).collect();
    let rows = [
        (
            "Culture",
            format!(
                "<a href=\"empires.html#cultures\">{}</a>",
                culture_name(empire.culture)
            ),
        ),
        ("Leaders", leaders.join("<br>")),
        (
            "Capital",
            esc(empire.capitals.first().map_or("", String::as_str)),
        ),
    ];
    let picture = building_portrait(
        data,
        BuildingType::TownCenter,
        empire.culture,
        &empire.name,
        "large",
    );
    let mut body = infobox(&picture, &rows);

    body.push_str("<h2 id=\"bonuses\">Bonuses</h2>\n<p>For the whole match, whichever leader you choose:</p>\n<ul>\n");
    for line in empire_bonuses(empire) {
        let _ = writeln!(body, "<li>{line}</li>");
    }
    body.push_str("</ul>\n");

    body.push_str(
        r#"<h2 id="signature">Signature units</h2>
"#,
    );
    for unit in data.game.unit_defs.signatures(&empire.id) {
        let trainers = trained_at(data, unit.unit_type)
            .into_iter()
            .map(|b| building_link(data, b))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            body,
            r#"<p>{} <a href="{}#signatures">{}</a> · {}<br>{}</p>
<p>Costs {}. Before bonuses it has {} hit points, {} armour and attack {} every {} ticks.</p>"#,
            signature_portrait(unit),
            unit_page(unit.unit_type),
            esc(&unit.name),
            trainers,
            signature_details(unit),
            cost(&unit.cost),
            unit.hp,
            unit.armor,
            attack_line(unit),
            unit.attack_cooldown_ticks
        );
    }
    body.push_str(
        r#"<p><a href="empires.html#signatures">Compare all signature units</a>.</p>
"#,
    );

    body.push_str("<h2 id=\"leaders\">Leaders</h2>\n<p>Each adds bonuses of their own.</p>\n<div class=\"leaders-row\">\n");
    for leader in &empire.leaders {
        let _ = writeln!(
            body,
            "<figure>{}<figcaption><strong>{}</strong><span>{}</span><span class=\"bonus\">{}</span></figcaption></figure>",
            leader_portrait(leader, "medallion large"),
            esc(&leader.name),
            esc(&leader.title),
            leader_bonuses(leader).join("<br>")
        );
    }
    body.push_str("</div>\n");
    let plays: Vec<String> = empire
        .leaders
        .iter()
        .map(|leader| {
            format!(
                "{} as {}",
                esc(&leader.name),
                a_style(&styles_of(data, empire, leader))
            )
        })
        .collect();
    let _ = writeln!(
        body,
        "<p>As computer opponents on Medium and Hard they play in the <a href=\"opponents.html#styles\">style</a> that suits them best: {}. Beside other opponents they may have to take another.</p>",
        plays.join(", ")
    );

    body.push_str("<h2 id=\"cities\">Cities</h2>\n<p>The first city takes one of the capitals; every later one a city name, drawn at random and never repeated.</p>\n<dl class=\"counters-list\">\n");
    let capitals: Vec<String> = empire.capitals.iter().map(|c| esc(c)).collect();
    let cities: Vec<String> = empire.cities.iter().map(|c| esc(c)).collect();
    let _ = writeln!(body, "<dt>Capitals</dt><dd>{}</dd>", capitals.join(", "));
    let _ = writeln!(body, "<dt>Cities</dt><dd>{}</dd>", cities.join(", "));
    body.push_str("</dl>\n");

    let _ = writeln!(
        body,
        "<h2 id=\"buildings\">Buildings</h2>\n<p>{} style, shared with {}.</p>",
        culture_name(empire.culture),
        {
            let others: Vec<String> = data
                .empires
                .iter()
                .filter(|e| e.culture == empire.culture && e.id != empire.id)
                .map(|e| format!("<a href=\"{}\">{}</a>", empire_page(e), esc(&e.name)))
                .collect();
            if others.is_empty() {
                "no other empire".to_owned()
            } else {
                others.join(", ")
            }
        }
    );
    body.push_str("<div class=\"gallery-grid\">\n");
    // Its own look of every building; wonders look the same for everyone.
    for building in BuildingType::ALL {
        if looks_alike(data, building) {
            continue;
        }
        let name = &data.building(building).name;
        let _ = writeln!(
            body,
            "<figure><a href=\"{}\">{}</a><figcaption>{}</figcaption></figure>",
            building_page(building),
            building_portrait(data, building, empire.culture, name, ""),
            esc(name)
        );
    }
    let citizen = unit_name(data, UnitType::Citizen);
    let _ = writeln!(
        body,
        "<figure><a href=\"{}\">{}</a><figcaption>{}</figcaption></figure>",
        unit_page(UnitType::Citizen),
        unit_portrait(UnitType::Citizen, empire.culture, citizen, ""),
        esc(citizen)
    );
    body.push_str("</div>\n");

    let links: Vec<(String, String)> = data
        .empires
        .iter()
        .map(|e| (empire_page(e), e.name.clone()))
        .collect();
    body.push_str(&navbox(
        "Empires",
        "empires.html",
        &links,
        &empire_page(empire),
    ));
    Page {
        lead: Some(empire.description.clone()),
        painting: Some(match empire.culture {
            Culture::European => "harbor",
            Culture::Mediterranean => "rome",
            Culture::Asian => "lantern",
        }),
        body,
        ..Page::new(
            empire.name.clone(),
            format!(
                "The {} in Rise of Empires: leaders, cities and buildings.",
                empire.name
            ),
        )
        .under("empires.html", "Empires")
    }
}
