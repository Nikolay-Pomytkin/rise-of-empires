//! The wiki's rules pages: the main page, and how the game plays. Prose is
//! written here; numbers come from the data and the sim's constants.

use std::fmt::Write as _;

use shared::{
    score, AiDifficulty, BuildingType, Domain, MapKind, Opening, UnitType, VictoryCondition,
};
use sim::systems::Strategy;

use super::catalogue::{empire_page, styles_of};
use super::{
    building_page, cost, esc, seconds, tiles, unit_page, Data, Page, Wiki, SECTIONS,
    TICKS_PER_SECOND,
};

pub(super) fn add(wiki: &mut Wiki, data: &Data) {
    wiki.add("index.html", main_page(data));
    wiki.add("economy.html", economy(data));
    wiki.add("combat.html", combat(data));
    wiki.add("victory.html", victory());
    wiki.add("maps.html", maps(data));
    wiki.add("opponents.html", opponents(data));
    wiki.add("controls.html", controls(data));
}

/// The first number a wonder's effect carries, read from the data: the
/// Grand Bazaar's trade bonus, Versailles' healing.
fn wonder_number(
    data: &Data,
    building: BuildingType,
    pick: fn(&shared::Effect) -> Option<u32>,
) -> u32 {
    data.building(building)
        .effects
        .iter()
        .find_map(pick)
        .expect("the wonder has that effect")
}

fn name_of(data: &Data, building: BuildingType) -> String {
    format!(
        "<a href=\"{}\">{}</a>",
        building_page(building),
        esc(&data.building(building).name)
    )
}

fn unit_of(data: &Data, unit: UnitType) -> String {
    format!(
        "<a href=\"{}\">{}</a>",
        unit_page(unit),
        esc(&data.unit(unit).name)
    )
}

/// "a, b and c".
fn and_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// `text` with its first letter a capital.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn list(items: &[String]) -> String {
    let mut html = String::from("<ul>\n");
    for item in items {
        let _ = writeln!(html, "<li>{item}</li>");
    }
    html.push_str("</ul>\n");
    html
}

/// A small number as prose writes it: 5 is "five".
fn in_words(n: u32) -> String {
    const NAMES: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    NAMES
        .get(n as usize)
        .map_or_else(|| n.to_string(), |name| (*name).to_owned())
}

/// "a farm, lumber camp or mine": the buildings `which` picks.
fn one_of(data: &Data, which: impl Fn(&shared::BuildingDef) -> bool) -> String {
    let names: Vec<String> = BuildingType::ALL
        .into_iter()
        .map(|building| data.building(building))
        .filter(|def| which(def))
        .map(|def| def.name.to_lowercase())
        .collect();
    match names.split_last() {
        Some((last, [])) => format!("a {last}"),
        Some((last, rest)) => format!("a {} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// What a farm, camp or mine puts in store as it is finished.
fn first_load(data: &Data) -> u32 {
    BuildingType::ALL
        .into_iter()
        .filter_map(|building| data.building(building).work)
        .map(|work| work.on_completion)
        .max()
        .unwrap_or(0)
}

/// The name of the age a data file calls `id`.
fn age_named<'a>(data: &'a Data, id: &'a str) -> &'a str {
    let age = data.game.tech_tree.get_age(id);
    age.map_or(id, |age| age.name.as_str())
}

/// Ages in order.
fn ages(data: &Data) -> Vec<&sim::AgeDef> {
    let mut ages: Vec<&sim::AgeDef> = data.game.tech_tree.ages.iter().collect();
    ages.sort_by_key(|age| age.order);
    ages
}

/// The buildings that must stand in a city, as a sentence's subject.
fn city_buildings(data: &Data) -> String {
    // Wonders stand in a city too, but they have their own page.
    let names: Vec<String> = BuildingType::ALL
        .into_iter()
        .filter(|building| data.building(*building).city_only)
        .filter(|building| !data.building(*building).is_wonder())
        .map(|building| plural(&data.building(building).name))
        .collect();
    let mut sentence = match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    if let Some(first) = sentence.get(..1) {
        sentence.replace_range(..1, &first.to_uppercase());
    }
    sentence
}

/// "Library" to "libraries", "Lumber Mill" to "lumber mills".
fn plural(name: &str) -> String {
    let lower = name.to_lowercase();
    match lower.strip_suffix('y') {
        Some(stem) => format!("{stem}ies"),
        None => format!("{lower}s"),
    }
}

/// The land units, as a list: every one of them rows across water once
/// its owner has a dockyard.
pub(super) fn rowers(data: &Data) -> String {
    let names: Vec<&str> = UnitType::ALL
        .into_iter()
        .filter(|&unit| data.unit(unit).domain == Domain::Land)
        .map(UnitType::line)
        .collect();
    and_list(&names)
}

// ---------------------------------------------------------------------------
// Main page
// ---------------------------------------------------------------------------

/// One line under each section on the main page.
fn blurb(file: &str) -> &'static str {
    match file {
        "economy.html" => "Citizens, workplaces, borders, cities, storage and roads",
        "rares.html" => "Sites over the map, the merchants who hold them and what each gives",
        "goals.html" => "What to work toward in a match, and what reaching it pays",
        "combat.html" => "Damage, counters, siege, aircraft and capturing cities",
        "victory.html" => "Capital, Conquest, Territory, Wonders, Classic and the score",
        "maps.html" => "Six layouts, river navigation, starting cities and climates",
        "units.html" => "Every unit's cost and stats, and who beats whom",
        "buildings.html" => "Every building, what it does and where it goes, and the wonders",
        "technologies.html" => "The eight ages, every research line and the unit upgrades",
        "empires.html" => "Every empire, its leaders and its cities",
        "opponents.html" => "Computer opponents and multiplayer",
        "controls.html" => "Mouse, hotkeys and the interface",
        _ => "",
    }
}

fn main_page(data: &Data) -> Page {
    let mut body = String::from("<div class=\"portals\">\n");
    for (file, title) in SECTIONS {
        let _ = writeln!(
            body,
            "<a class=\"portal\" href=\"{file}\"><img src=\"../img/tile-{}.webp\" alt=\"\" loading=\"lazy\" width=\"640\" height=\"520\"><span class=\"portal-title\">{}</span><span class=\"portal-sub\">{}</span></a>",
            file.trim_end_matches(".html"),
            esc(title),
            blurb(file)
        );
    }
    body.push_str("</div>\n");

    let start = &data.start;
    let ages = ages(data);
    let age_names: Vec<String> = ages
        .iter()
        .map(|age| {
            format!(
                "<a href=\"technologies.html#{}\">{}</a>",
                age.id,
                esc(&age.name)
            )
        })
        .collect();
    let facts = [
        format!(
            "You start with a {}, {} citizens and {}, a forest of {} trees and a mountain of {} peaks close by.",
            name_of(data, BuildingType::TownCenter),
            start.citizens,
            cost(&start.resources),
            start.forest,
            start.peaks
        ),
        "Six resources: food, wood, stone, gold, knowledge and, from the Industrial Age, oil. None of them runs out.".to_owned(),
        format!(
            "{} ages, from the first to the last: {}.",
            age_names.len(),
            age_names.join(", ")
        ),
        {
            let wonders = BuildingType::ALL
                .into_iter()
                .filter(|&b| data.building(b).is_wonder())
                .count();
            format!(
                "{} units and {} buildings, {wonders} of them <a href=\"wonders.html\">wonders</a>.",
                UnitType::ALL.len(),
                BuildingType::ALL.len()
            )
        },
        format!(
            "Up to {} players: you and as many as {} computer opponents, or other people online.",
            shared::MAX_PLAYERS,
            shared::MAX_AI_OPPONENTS
        ),
        "Cities are captured, never destroyed.".to_owned(),
    ];
    body.push_str("<div class=\"halves\">\n<section>\n<h2 id=\"glance\">At a glance</h2>\n");
    body.push_str(&list(&facts));

    body.push_str(
        "</section>\n<section>\n<h2 id=\"start\">First minutes</h2>\n<ol class=\"steps\">\n",
    );
    let steps = [
        format!(
            "Put citizens on a {} or two and a {}. Keep the {} training more.",
            name_of(data, BuildingType::Farm),
            name_of(data, BuildingType::LumberCamp),
            name_of(data, BuildingType::TownCenter)
        ),
        format!(
            "Add a {} by the mountain once you have the wood.",
            name_of(data, BuildingType::Mine)
        ),
        format!(
            "Build a {} and a {}. Send a {} exploring (<kbd>E</kbd>).",
            name_of(data, BuildingType::Barracks),
            name_of(data, BuildingType::Library),
            unit_of(data, UnitType::Scout)
        ),
        format!(
            "Complete any {} of the {} starting tracks at the {}, then advance to the {} for a higher population cap, more storage and the next research.",
            ages.get(1).map_or(0, |age| age.needs_research),
            data.game.tech_tree.library_tracks_in(&data.game.tech_tree.first_age().id).count(),
            name_of(data, BuildingType::Library),
            esc(ages.get(1).map_or("next age", |age| age.name.as_str()))
        ),
        "Found more cities to claim land, then go and take theirs.".to_owned(),
    ];
    for step in steps {
        let _ = writeln!(body, "<li>{step}</li>");
    }
    body.push_str("</ol>\n</section>\n</div>\n");

    Page {
        lead: Some(
            "Rules, units, buildings, research and empires, generated from the game's own data files."
                .to_owned(),
        ),
        body,
        ..Page::new(
            "Rise of Empires wiki",
            "The Rise of Empires wiki: rules, units, buildings, research and empires, from the game's own data.",
        )
    }
}

// ---------------------------------------------------------------------------
// Economy
// ---------------------------------------------------------------------------

fn economy(data: &Data) -> Page {
    let mut body = String::new();
    let citizen = data.unit(UnitType::Citizen);
    let town_center = data.building(BuildingType::TownCenter);

    let _ = writeln!(
        body,
        "<p>Citizens build everything and then work in it. A {} costs {}, plus {} for every one ordered before it.</p>",
        unit_of(data, UnitType::Citizen),
        cost(&citizen.cost),
        cost(&citizen.cost_step)
    );

    body.push_str("<h2 id=\"resources\">Resources</h2>\n");
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Resource</th><th>From</th><th>Per worker a minute</th></tr></thead>\n<tbody>\n");
    let mut rows: Vec<(shared::ResourceType, String, String)> = Vec::new();
    for building in BuildingType::ALL {
        let def = data.building(building);
        if let Some(work) = &def.work {
            let who = if work.workers == UnitType::Citizen {
                name_of(data, building)
            } else {
                format!(
                    "{} in a {}",
                    unit_of(data, work.workers),
                    name_of(data, building)
                )
            };
            rows.push((work.resource, who, work.per_minute.to_string()));
        }
    }
    if let Some(fishing) = data.unit(UnitType::FishingBoat).fishing {
        let boat = unit_of(data, UnitType::FishingBoat);
        rows.push((
            shared::ResourceType::Food,
            format!("{boat} at a fish site"),
            fishing.food_per_minute.to_string(),
        ));
        rows.push((
            shared::ResourceType::Gold,
            format!("{boat} at a fish site"),
            fishing.gold_per_minute.to_string(),
        ));
    }
    let caravan = data.unit(UnitType::Caravan);
    rows.push((
        shared::ResourceType::Gold,
        format!(
            "{} between two of your cities",
            unit_of(data, UnitType::Caravan)
        ),
        format!(
            "{} on a {}-tile route (more the farther)",
            shared::gold_per_minute(30, (caravan.speed * 100.0).round() as u32, 0),
            30
        ),
    ));
    rows.sort_by_key(|(resource, ..)| *resource as u8);
    for (resource, from, rate) in rows {
        let _ = writeln!(
            body,
            "<tr><td class=\"name\"><span class=\"res res-{w}\">{}</span></td><td>{from}</td><td>{rate}</td></tr>",
            super::resource_name(resource),
            w = resource.word()
        );
    }
    body.push_str("</tbody></table></div>\n");
    body.push_str("<p>Rates are before boosts and research. Nothing runs out.</p>\n");

    body.push_str("<h2 id=\"building\">Building</h2>\n");
    body.push_str(&list(&[
        "Select citizens, pick a building and click the map. The cost is paid when the foundation is laid.".to_owned(),
        "Every builder adds as much as the first: two build twice as fast.".to_owned(),
        "On dry land inside your borders, clear of other buildings and resources. Most buildings must have their centre inside a city as well; see each building's placement.".to_owned(),
        format!(
            "Citizens who finish {} stay on as its workers. The first load of {} goes straight into store: {} of its resource.",
            one_of(data, |def| def.work.is_some_and(|w| w.workers == UnitType::Citizen)),
            one_of(data, |def| def.work.is_some_and(|w| w.on_completion > 0)),
            first_load(data)
        ),
        "Right click one of your buildings with citizens to build, work in or repair it.".to_owned(),
        "Laid it in the wrong place? Select the foundation and click Cancel, or press Delete. It is gone at once and you get back what was not built yet, less any damage and as far as your stores have room. A finished building can't be taken back, and nor can a foundation in a city you have just captured until the city has settled.".to_owned(),
    ]));

    body.push_str("<h2 id=\"work\">Finding work</h2>\n");
    let _ = writeln!(
        body,
        "<p>A citizen idle for {} seconds goes to the nearest building that can use it: a site under construction, or a workplace with a free place. Without a {} it looks only on its own stretch of land.</p>",
        sim::systems::FIND_WORK_AFTER_SECONDS,
        name_of(data, BuildingType::Dockyard)
    );

    body.push_str("<h2 id=\"borders\">Borders and cities</h2>\n");
    body.push_str(&list(&[
        format!(
            "Each city claims the land within {} tiles. Civic research pushes that out.",
            tiles(shared::BORDER_RADIUS)
        ),
        format!(
            "Its district extends {} tiles from the centre. {} must have their centre in a city.",
            tiles(shared::CITY_RADIUS),
            city_buildings(data)
        ),
        format!(
            "Every city starts as a Small City on a {lot}×{lot} lot. From the {}, {} distinct building types make it a Large City. From the {}, {} make it a Major City.",
            age_named(data, shared::LARGE_CITY_AGE),
            in_words(shared::LARGE_CITY_TYPES as u32),
            age_named(data, shared::MAJOR_CITY_AGE),
            in_words(shared::MAJOR_CITY_TYPES as u32),
            lot = town_center.footprint,
        ),
        "Only finished, settled buildings in the city count. The city itself, walls and gates do not count. A building in overlapping districts belongs to the nearest city of its owner. A city shrinks if it loses enough types. Its footprint stays the same.".to_owned(),
        "Select a settled city and use <strong>Town Bell</strong> beside Train Citizen to call its nearest citizens. Small, Large and Major cities shelter 4, 6 and 8 people. Construction and repair crews stay at work. Citizens stop earning as they run and are safe only once inside. The city gains 1 armor while occupied.".to_owned(),
        "<strong>All Clear</strong> calls off anyone still running and lets everyone out. Citizens return to their former workplaces if a place is still free. A new order on the way to shelter cancels that citizen’s call.".to_owned(),
        format!(
            "At most {} at first, and one more per level of <a href=\"technologies.html#civic\">Civic</a> research at a library.",
            super::base_city_limit()
        ),
        format!(
            "Inside a city district, a finished {castle} extends the national border by {} tiles and a {temple} by {} (more with <a href=\"combat.html#temples\">religion</a>). Only the largest bonus in each city applies.",
            data.building(BuildingType::Castle).border_push,
            data.building(BuildingType::Temple).border_push,
            castle = name_of(data, BuildingType::Castle),
            temple = name_of(data, BuildingType::Temple)
        ),
        format!(
            "Outside the district, a finished castle near the border can claim neutral ground up to {} tiles beyond the line. The gain is local and lasts only while a castle covers it. A chain of castles cannot push the line farther.",
            shared::FRONTIER_PUSH
        ),
        format!(
            "Enemy units inside your borders lose {} HP a second to attrition, except scouts, aircraft in flight, soldiers garrisoned in a castle, those fighting, and the units of whoever holds the {}.",
            sim::systems::ATTRITION_PER_SECOND,
            name_of(data, BuildingType::StatueOfLiberty)
        ),
        format!(
            "The opposite holds at home: a wounded unit inside its own borders, or sheltering in a building there, gets back {}&#8240; of its hit points a second (at least 1), unless it is fighting. A soldier sent home mends in a few minutes.",
            sim::systems::HEAL_PER_MILLE_PER_SECOND
        ),
        format!(
            "Whoever holds {} heals {} more hit points a second at home.",
            name_of(data, BuildingType::Versailles),
            wonder_number(data, BuildingType::Versailles, |e| match e {
                shared::Effect::Healing { per_second } => Some(*per_second),
                _ => None,
            })
        ),
        "Every city gets a name from its empire's list: the first a capital, later ones a city, never repeated.".to_owned(),
    ]));

    body.push_str("<h2 id=\"boosts\">Boosts</h2>\n");
    let boosters: Vec<String> = [
        BuildingType::Granary,
        BuildingType::LumberMill,
        BuildingType::Smelter,
        BuildingType::Refinery,
    ]
    .into_iter()
    .filter_map(|building| {
        let boost = data.building(building).boost.as_ref()?;
        let area = if boost.lands {
            "anywhere on its city's lands, out to its borders"
        } else {
            "in its city"
        };
        Some(format!(
            "{}: +{}% {} {area}",
            name_of(data, building),
            boost.percent,
            boost.resource.word()
        ))
    })
    .collect();
    body.push_str(&list(&boosters));
    body.push_str("<p>One of each per city. Their upgrades count everywhere, but a city without its own gets no boost.</p>\n");

    body.push_str("<h2 id=\"storage\">Storage</h2>\n");
    // Every other building that stores something, from the data.
    let stores: Vec<&str> = BuildingType::ALL
        .into_iter()
        .filter(|&building| building != BuildingType::TownCenter)
        .filter(|&building| data.building(building).storage.total() > 0)
        .map(BuildingType::plural)
        .collect();
    let _ = writeln!(
        body,
        "<p>Each city stores {}. {} add their own, and <a href=\"technologies.html#commerce\">Commerce</a> research and every <a href=\"technologies.html#ages\">age</a> add to every resource. Income past the limit is lost. What you get back for a cancelled unit or research is paid in full, past the limit too; for a foundation you take back, only as far as your stores have room.</p>",
        cost(&town_center.storage),
        capitalised(&and_list(&stores))
    );

    body.push_str("<h2 id=\"population\">Population</h2>\n<div class=\"table-wrap\"><table class=\"stats compact\">\n<thead><tr><th>Age</th><th>Cap</th></tr></thead>\n<tbody>\n");
    for age in ages(data) {
        let _ = writeln!(
            body,
            "<tr><td class=\"name\"><a href=\"technologies.html#{}\">{}</a></td><td>{}</td></tr>",
            age.id,
            esc(&age.name),
            age.population_cap
        );
    }
    let larger_units: Vec<String> = UnitType::ALL
        .into_iter()
        .filter(|&unit| data.unit(unit).population > 1)
        .map(|unit| format!("{} ({})", unit_of(data, unit), data.unit(unit).population))
        .collect();
    let _ = writeln!(
        body,
        "</tbody></table></div>\n<p><a href=\"technologies.html#military\">Military</a> research raises it further. Most units take one place. The exceptions are {}. Upgrades don't change how many places a unit takes.</p>",
        larger_units.join(", ")
    );

    body.push_str("<h2 id=\"roads\">Roads</h2>\n");
    let _ = writeln!(
        body,
        "<p>Roads lay themselves: a ring round every finished building, a way from each building in your borders to your nearest city, and a trade road between two cities once a caravan has made the trip. Units on foot and horseback move {}% faster on them. Roads never block anything.</p>",
        sim::systems::ROAD_SPEED_PERCENT - 100
    );

    body.push_str("<h2 id=\"trade\">Trade</h2>\n");
    let _ = writeln!(
        body,
        "<p>Gold comes from {boat}s at fish sites, {caravan}s, <a href=\"combat.html#temples\">taxes</a>, merchants at some <a href=\"rares.html\">rare resources</a> and some <a href=\"wonders.html\">wonders</a>. A {market} (one per city, from the {age}) trains caravans and merchants. A caravan walks between two of your trade posts (markets and cities) in different cities and is paid gold each time it arrives at one, unless it was last paid in that same city: a new caravan's first pay is at the far end, and going between a city and its own market pays nothing.</p>",
        boat = unit_of(data, UnitType::FishingBoat),
        caravan = unit_of(data, UnitType::Caravan),
        market = name_of(data, BuildingType::Market),
        age = data
            .building(BuildingType::Market)
            .required_age
            .as_deref()
            .and_then(|id| data.game.tech_tree.get_age(id))
            .map_or_else(|| "start".to_owned(), |age| esc(&age.name)),
    );
    let trip = |route: u32| shared::gold_per_trip(route);
    body.push_str(&list(&[
        format!(
            "A trip pays the route's length in tiles (along its longer side) squared, over {}, and at most {} gold: {} for 20 tiles, {} for 30, {} for 60. Cities too close together pay nothing.",
            shared::TRADE_DIVISOR,
            shared::MAX_GOLD_PER_TRIP,
            trip(20),
            trip(30),
            trip(60)
        ),
        "So a far city pays more a minute, not just more a trip: a caravan makes fewer trips on a long route, but each pays more by more.".to_owned(),
        format!(
            "Whoever holds the {} is paid {}% more a trip, beyond that most.",
            name_of(data, BuildingType::GrandBazaar),
            wonder_number(data, BuildingType::GrandBazaar, |e| match e {
                shared::Effect::TradeBonus { percent } => Some(*percent),
                _ => None,
            })
        ),
        "The first time a caravan arrives at the far end of its route, a trade road is laid between the two, close to the straight line between them, and caravans walk it from then on, faster than over open ground. It lasts as long as both ends stand. Roads stay on land, so cities across water get none.".to_owned(),
        "Each settled city supports one caravan, including the capital. All markets share these places. Idle caravans and orders in the queue count too. Losing a city leaves your caravans in play. Extra orders wait for a free place.".to_owned(),
        "A new caravan sets out for your farthest city. Select a caravan to see all active routes in red, with its own route brighter. Select a market to see just its routes or a town center for the whole city. Right click another city or market with a caravan selected to change its route. Any other order ends trading.".to_owned(),
        "If one end of its route is lost, a caravan trades with your nearest other city instead, or stops if there is none. Caravans never fight.".to_owned(),
        "With a dockyard, caravans row across water by themselves, so cities on other islands trade too. Without one, a caravan trades only with cities on its own land.".to_owned(),
        "What trade brings in counts in your income, like work, and storage limits it.".to_owned(),
    ]));

    body.push_str("<h2 id=\"market\">The market</h2>\n");
    let market = shared::MarketPrices::default();
    let price_of = |resource: shared::ResourceType| {
        format!("{} {}", resource.word(), shared::base_price(resource))
    };
    let _ = writeln!(
        body,
        "<p>At a {market} you buy and sell food, wood, stone and, from the {oil_age}, oil, {lot} at a time, for gold. Every player trades at the same prices, and every trade moves them: each lot bought makes that resource {step}% dearer for everyone, and each lot sold {step}% cheaper. When trading stops, each price creeps back a gold every {settle} seconds to where it started, in gold a lot: {starts}.</p>",
        market = name_of(data, BuildingType::Market),
        lot = shared::LOT,
        step = shared::STEP_PERCENT,
        settle = shared::SETTLE_SECONDS,
        starts = shared::TRADED
            .iter()
            .map(|&r| price_of(r))
            .collect::<Vec<_>>()
            .join(", "),
        oil_age = data
            .building(BuildingType::OilWell)
            .required_age
            .as_deref()
            .and_then(|id| data.game.tech_tree.get_age(id))
            .map_or_else(|| "start".to_owned(), |age| esc(&age.name)),
    );
    let wood = shared::ResourceType::Wood;
    body.push_str(&list(&[
        format!(
            "The market takes {}%: a lot costs that much more than the price to buy, and pays that much less to sell. At the starting price, {} wood costs {} gold and sells for {}. So buying and selling straight back always loses gold.",
            shared::SPREAD_PERCENT,
            shared::LOT,
            market.gold_for(wood, shared::Deal::Buy).unwrap_or(0),
            market.gold_for(wood, shared::Deal::Sell).unwrap_or(0),
        ),
        format!(
            "Prices stay between {} and {} gold a lot.",
            shared::MIN_PRICE,
            shared::MAX_PRICE
        ),
        "A trade needs everything it takes and room for everything it gives: you can't buy what you have no storage for.".to_owned(),
        "Computer opponents trade too. One with a store nearly full sells the surplus, and one with gold piling up buys what it has least of, so their trading moves your prices as well.".to_owned(),
    ]));

    body.push_str("<h2 id=\"rares\">Rare resources</h2>\n");
    let _ = writeln!(
        body,
        "<p>Horses, salt, copper, silk and more lie in sites over the map, each with a bonus for whoever holds it. Your merchants, trained at a {market}, hold one by camping at its site: see <a href=\"rares.html\">Rare resources</a>.</p>",
        market = name_of(data, BuildingType::Market),
    );

    body.push_str("<h2 id=\"water\">Water</h2>\n");
    let _ = writeln!(
        body,
        "<p>Without a {dock}, land units stay on their own land. Once one is finished, your {rowers} row across water by themselves. The {boat}, {regular} and {heavy} stay on the water.</p>\
        <p>Only ships fight on the water. A unit rowing strikes nothing, not even back; sent to attack, it comes ashore first. It never rows out after something on the water, though archers on the beach can shoot a boat in reach.</p>",
        dock = name_of(data, BuildingType::Dockyard),
        rowers = rowers(data),
        boat = unit_of(data, UnitType::FishingBoat),
        regular = unit_of(data, UnitType::Warship),
        heavy = unit_of(data, UnitType::HeavyWarship),
    );
    body.push_str(&list(&[
        "Computer opponents whose rivals are all over the sea build a dockyard, then send the army across together.".to_owned(),
    ]));

    Page {
        body,
        ..Page::new(
            "Economy",
            "How the economy works in Rise of Empires: resources, building, borders, storage, roads and trade.",
        )
    }
}

// ---------------------------------------------------------------------------
// Combat
// ---------------------------------------------------------------------------

fn combat(data: &Data) -> Page {
    let mut body = String::new();
    let soldiers: Vec<String> = UnitType::MILITARY
        .into_iter()
        .map(|unit| unit_of(data, unit))
        .collect();
    let _ = writeln!(
        body,
        "<p>Military units: {}. Citizens also fight back with their tools.</p>",
        soldiers.join(", ")
    );

    body.push_str("<h2 id=\"counters\">Counters</h2>\n");
    let mut counters = Vec::new();
    for unit in UnitType::ALL {
        let def = data.unit(unit);
        // (Aircraft have no bonuses: see their own section.)
        if def.bonus_vs.values().all(|percent| *percent <= 100) {
            continue;
        }
        let targets: Vec<String> = def
            .bonus_vs
            .iter()
            .filter(|(_, percent)| **percent > 100)
            .map(|(target, percent)| {
                format!(
                    "{} (+{}%)",
                    unit_of(data, *target),
                    percent.saturating_sub(100)
                )
            })
            .collect();
        counters.push(format!(
            "{}: more damage to {}",
            unit_of(data, unit),
            targets.join(", ")
        ));
    }
    body.push_str(&list(&counters));
    body.push_str("<p>The full chart is on <a href=\"units.html#counters\">Units</a>.</p>\n");

    body.push_str("<h2 id=\"damage\">Damage</h2>\n");
    body.push_str(&list(&[
        "A blow does its attack, times its bonus against that kind of unit, less the target's armour. Never less than 1.".to_owned(),
        "Most units do their full attack against a unit they have no bonus for. Siege engines and heavy warships do less.".to_owned(),
        "Against a building, each unit does its own share of its attack. Siege engines and heavy warships hit buildings especially hard. Each unit's page lists the percentage.".to_owned(),
        "Arrows always hit.".to_owned(),
    ]));

    body.push_str("<h2 id=\"fighting\">Fighting</h2>\n");
    body.push_str(&list(&[
        format!(
            "Idle soldiers take on enemies they see, and return to their spot once the fight is over or has drawn them {} tiles away.",
            tiles(sim::systems::LEASH)
        ),
        "A move walks past enemies. An attack-move (<kbd>A</kbd>, then click) fights on the way; it walks round walls while there is a way round, and breaks through where there is none. A right click on an enemy fights that one until it falls.".to_owned(),
        format!(
            "Soldiers who have taken on a building by themselves turn on enemy soldiers who strike them or come within {} tiles, unless a wall is between them. Siege engines and heavy warships stay at the building, and so does everyone you ordered to attack it. If they can't get at a citizen, at work between a mine and the rocks round it, they take on somebody else, or the mine.",
            tiles(sim::systems::TURNS_ON)
        ),
        format!(
            "A soldier's stance says how far it goes after an enemy it takes on by itself, and is set on the army's card. Aggressive: as far as it takes, and it stays where the fight ends. Defensive, which every soldier starts with: up to {} tiles from where it stood, then it walks back, taking on nobody on the way. Hold ground: not a step, it strikes only what comes within its reach. A stance lasts until you change it, whatever else you order, and an order to attack something is always carried out.",
            tiles(sim::systems::LEASH)
        ),
        format!(
            "<a href=\"{}\">Mounted archers</a> keep their distance. When soldiers on foot come near to strike them, they ride off while they load, turn and shoot again. They don't run from horsemen, who would catch them, nor while they hold their ground.",
            unit_page(UnitType::MountedArcher)
        ),
        "A patrol (<kbd>P</kbd>, then click) walks soldiers back and forth between where they stand and the place you clicked, each in its own spot of the formation, until they are given another order. They fight what they meet as their stance allows, then go on with their round; an end they can't get to is moved to where they had to stop. A selected soldier's patrol is drawn on the map.".to_owned(),
        "Drag with the right button to form up: the units line up in rows across the way you dragged, the front line hand-to-hand foot soldiers, then archers, then riders and vehicles, with siege engines and civilians at the back, and they turn to face that way once in place.".to_owned(),
        format!(
            "Citizens strike back at whoever hits them, chase at most {} tiles, then go back to work.",
            tiles(sim::systems::CITIZEN_LEASH)
        ),
        "Fighters in an enemy's borders take no attrition while their enemy is within reach, so a siege doesn't wear away.".to_owned(),
    ]));

    body.push_str("<h2 id=\"siege\">Siege</h2>\n");
    let engines: Vec<String> = data
        .building(BuildingType::SiegeFactory)
        .trains
        .iter()
        .map(|unit| {
            let def = data.unit(*unit);
            format!(
                "{}: reach {} tiles, {}% of its attack against buildings",
                unit_of(data, *unit),
                tiles(def.attack_range),
                def.vs_buildings
            )
        })
        .collect();
    let _ = writeln!(
        body,
        "<p>Built at a {}. A little slower than infantry, slow to reload and light against people, so they belong behind an army. Infantry and cavalry make short work of them. With a dockyard they row across water like any other land unit, and they still don't fight while they do.</p>",
        name_of(data, BuildingType::SiegeFactory)
    );
    body.push_str(&list(&engines));

    let heavy = data.unit(UnitType::HeavyWarship);
    let _ = writeln!(
        body,
        "<h2 id=\"warships\">Warships</h2>\n<p>The {} fights other ships. The {} is a heavy warship with more hit points and longer range, but it sails slowly and is vulnerable to regular warships. It can reach buildings up to {} tiles away on shore, doing {}% of its attack against buildings and {}% against units it has no bonus for. <a href=\"empires.html#bonuses\">Leader bonuses</a> for warships apply to both lines.</p>",
        unit_of(data, UnitType::Warship),
        unit_of(data, UnitType::HeavyWarship),
        tiles(heavy.attack_range),
        heavy.vs_buildings,
        heavy.vs_units
    );

    body.push_str("<h2 id=\"aircraft\">Aircraft</h2>\n");
    body.push_str(&aircraft(data));

    body.push_str("<h2 id=\"missiles\">Nuclear strikes</h2>\n");
    body.push_str(&list(&[
        format!("Research General Staff at a Library in the Modern Age. Build a {} from the Military tab, one per city. Select it and choose <b>Prepare</b>. Only human players give these orders.", name_of(data, BuildingType::MissileSilo)),
        "Choose <b>Target</b> and click an explored tile. Check the ring. Click elsewhere to move it, or right-click or press <kbd>Esc</kbd> to cancel. Confirm with <b>Launch</b> on the silo. You cannot recall it.".into(),
        format!("Everyone sees the target on the map and minimap and has {} seconds to move. The strike deals {} damage to exposed units and buildings whose centres are within {} tiles, including your own. Finished wonders are safe. A strike cannot take a city or bring it below {}% health.", shared::WARNING_SECONDS, shared::BLAST_DAMAGE, tiles(shared::BLAST_RADIUS), shared::CITY_FLOOR_PERCENT),
        format!("The limit is the number of starting empires plus two, with a minimum of {} launches. Each launch counts against everyone. The final button reads <b>End match</b>. Once confirmed, the last strike ends the match on impact. Only players still in the match draw. Earlier defeats, resignations and departures stand.", shared::launch_limit(2)),
    ]));

    body.push_str("<h2 id=\"buildings\">Buildings</h2>\n");
    body.push_str(&list(&[
        "A building brought to nothing is gone, with whatever it was training, except a city (below). A finished <a href=\"wonders.html\">wonder</a> can't be attacked at all.".to_owned(),
        "Right click a damaged building of yours with citizens to repair it, free, at the pace of construction.".to_owned(),
        format!(
            "Loot: whoever strikes the last blow on a rival's building takes {}% of its price, as far as their storage has room. A foundation yields that share of what was built of it, so a site just laid yields next to nothing.",
            shared::LOOT_PERCENT
        ),
    ]));

    body.push_str("<h2 id=\"castles\">Castles</h2>\n");
    let castle = data.building(BuildingType::Castle);
    let mut castle_lines = vec![format!(
        "From the {}, you can build any number of castles on clear land inside your borders, even outside city districts. A finished {} shoots at the nearest enemy unit within reach of its walls, and the unit it hits turns on it.",
        castle
            .required_age
            .as_deref()
            .and_then(|age| data.game.tech_tree.get_age(age))
            .map_or("Medieval Age", |age| age.name.as_str()),
        name_of(data, BuildingType::Castle)
    )];
    if let Some(attack) = castle.attack {
        castle_lines.push(format!(
            "Every {} it looses {} arrows, and one more for each soldier garrisoned inside, up to {}.",
            seconds(attack.cooldown_ticks),
            attack.arrows,
            attack.max_arrows
        ));
    }
    if let Some(garrison) = &castle.garrison {
        castle_lines.push(format!(
            "Select soldiers and right click your castle to garrison them: up to {} go inside, out of sight, out of the fighting and spared attrition. They take no orders until you let them out from its command card.",
            garrison.capacity
        ));
    }
    castle_lines.push(
        "If a castle falls or changes hands, its garrison comes out alive and still yours."
            .to_owned(),
    );
    body.push_str(&list(&castle_lines));

    body.push_str("<h2 id=\"walls\">Walls</h2>\n");
    let wall = data.building(BuildingType::Wall);
    let gate = data.building(BuildingType::Gate);
    let mut lines = vec![
        format!(
            "From the {age}, walls follow your border and beaches inside your territory. Choose {name} in the build menu, click where the wall starts and again where it ends: {cost} a piece, at most {most} pieces at a time. Along a beach the wall stays on the land side of the shore.",
            age = wall
                .required_age
                .as_deref()
                .and_then(|age| data.game.tech_tree.get_age(age))
                .map_or("Classical Age", |age| age.name.as_str()),
            name = name_of(data, BuildingType::Wall),
            cost = cost(&wall.cost),
            most = shared::walls::MAX_WALL_TILES,
        ),
        format!(
            "Gates go in by themselves at road crossings and about every {} tiles along open stretches. Inland, a gate needs open ground on both sides. On a beach, only the land side needs to be clear. Your own units walk through your gates; to anyone else a gate is as shut as the wall.",
            shared::walls::GATE_EVERY
        ),
        "Select a piece that isn't finished to cancel it alone, or with everything still unbuilt of its wall. Its builders go on to the next piece.".to_owned(),
        "The citizens you have selected build it a piece after another, each going on to the nearest piece left when one is done. Where a building stands on the border, the wall leaves that tile to it. Through a wood or past a mountain it goes right up to the trees and peaks, and puts a piece among them wherever two stand far enough apart for someone to walk between.".to_owned(),
        format!(
            "Where something people walk over lies on the border (a farm, an oil seep, or a rare resource with the ground round it where merchants camp), the wall goes round its far side, up to {} tiles past your border on land no one holds, so it ends up inside the wall. Where that side is someone else's land, the wall goes round the near side instead, with a gate in it so your own can still get there.",
            shared::walls::PAST_BORDER
        ),
        format!(
            "A piece has {} hit points and {} armour, a gate the same. Soldiers who find no one to fight attack the wall in their way; siege engines and infantry bring it down fastest. A wall changes hands with its city.",
            wall.hp, wall.armor
        ),
        "Select any finished gate to buy upgrades for your entire empire. Pay once per tier, in order. Every gate uses your highest tier, including gates built later. Captured gates use the new owner's upgrades and cannot fire until they finish assimilating.".to_owned(),
        "A solid circle around the selected gate shows its current range. Before the first upgrade, a dashed circle previews the range of arrow slits.".to_owned(),
    ];
    for fitting in &gate.gate_upgrades {
        let attack = fitting.attack;
        lines.push(format!(
            "{} ({}): every {} each gate fires {} of attack {}, {} tiles from its walls.",
            fitting.kind.label(),
            cost(&fitting.cost),
            seconds(attack.cooldown_ticks),
            fitting.kind.volley_phrase(attack.arrows),
            attack.attack,
            tiles(attack.range)
        ));
    }
    body.push_str(&list(&lines));

    body.push_str("<h2 id=\"temples\">Temples</h2>\n");
    let temple = data.building(BuildingType::Temple);
    let mut temple_lines = vec![format!(
        "From the {}, one per city. While a finished {} stands in a city, the city shoots at the nearest enemy unit within reach of its walls.",
        temple
            .required_age
            .as_deref()
            .and_then(|age| data.game.tech_tree.get_age(age))
            .map_or("Classical Age", |age| age.name.as_str()),
        name_of(data, BuildingType::Temple),
    )];
    if let Some(attack) = temple.arms_city {
        temple_lines.push(format!(
            "Every {} it looses {} arrows of attack {}, {} tiles from its walls.",
            seconds(attack.cooldown_ticks),
            attack.arrows,
            attack.attack,
            attack.range
        ));
    }
    temple_lines.push(
        "<a href=\"technologies.html#religion\">Religion</a>, researched at a temple, pushes every temple's border further, lets the cities they arm shoot further, and gives every city more hit points.".to_owned(),
    );
    temple_lines.push(format!(
        "<a href=\"technologies.html#taxation\">Taxation</a>, also at a temple, pays gold every minute for the land inside your borders: at 100%, a gold for every {} land tiles, so a wider border pays more. <a href=\"technologies.html#commerce\">Commerce</a> raises taxes too, without a temple.",
        shared::TAX_TILES
    ));
    body.push_str(&list(&temple_lines));

    body.push_str("<h2 id=\"capture\">Capturing cities</h2>\n");
    let assimilation = sim::ASSIMILATION_SECONDS;
    body.push_str(&list(&[
        "A finished city brought to nothing passes to whoever struck the last blow, at a third of its health.".to_owned(),
        "All the land that belonged to it goes with it, and every building of the old owner's on that land, out to the borders. What they were training is refunded to the old owner.".to_owned(),
        "Scholars at work in its university go along. Soldiers in a castle come out, still the old owner's. Squadrons on the ground at an airfield are lost.".to_owned(),
        format!(
            "It then assimilates for {}: it trains and researches nothing and can't be repaired, and the old owner can still take it back.",
            seconds(assimilation * TICKS_PER_SECOND)
        ),
    ]));

    Page {
        body,
        ..Page::new(
            "Combat",
            "How fighting works in Rise of Empires: counters, damage, attrition and capturing cities.",
        )
    }
}

/// How squadrons fly, what they do and what stops them.
fn aircraft(data: &Data) -> String {
    let squadron = data.unit(UnitType::Squadron);
    let field = data.building(BuildingType::Airfield);
    let Some(flight) = squadron.flight else {
        return String::new();
    };
    let opens = field
        .required_age
        .as_deref()
        .and_then(|age| data.game.tech_tree.get_age(age))
        .map_or("", |age| age.name.as_str());
    list(&[
        format!(
            "From the {opens}, an {} trains squadrons and is home to {} of them. You order them from there, never one by one: select it (or several), then choose.",
            name_of(data, BuildingType::Airfield),
            field.squadrons
        ),
        format!(
            "<strong>Raid</strong> (<kbd>R</kbd>, then click): every squadron that is ready flies to the place, drops its bombs and comes home. They bomb the enemy building, ship or siege engine nearest where you clicked, within {} tiles; with none there, the nearest enemy of any other kind. Hold <kbd>Shift</kbd> as you click to send one squadron at a time. You can't raid a place you have never seen.",
            tiles(shared::RAID_SPREAD)
        ),
        format!(
            "<strong>Cover</strong> (<kbd>C</kbd>, then click): they circle over the place for {} seconds, fight enemy aircraft that come within {} tiles of it, go home to rearm and come back, until you move them or call them home (<kbd>S</kbd>).",
            flight.cover_seconds,
            tiles(shared::COVER_RADIUS)
        ),
        format!(
            "Each flight burns {} oil a squadron, and takes {} seconds to rearm from. With no oil they stay on the ground.",
            flight.oil, flight.rearm_seconds
        ),
        format!(
            "Squadrons at home go up by themselves to meet a raid on anything of yours within {} tiles of them. A siren warns you, and they take off, once the raiders are within {} tiles of what they are after.",
            tiles(shared::GUARD_RADIUS),
            tiles(shared::RAID_WARNING)
        ),
        "A plane stands on the airfield for each squadron at home, so you see at a glance who is out. A squadron flies with three planes, two or one, as its hit points go.".to_owned(),
        format!(
            "Bombs do {}% of their attack to soldiers, and never bring a city below {}% of its hit points: taking one is for soldiers.",
            squadron.vs_units,
            shared::CITY_FLOOR_PERCENT
        ),
        format!(
            "What brings them down: the {gun}, the {ship}, other squadrons, and soldiers with the weapons for it, who shoot at those overhead as they stand or walk while nobody on the ground keeps them busy: {soldiers}. One gun or one {ship} lets most of a raid through; two or three together shoot most of it down.",
            gun = name_of(data, BuildingType::AntiAirGun),
            ship = super::catalogue::ships_against_aircraft(data),
            soldiers = super::catalogue::against_aircraft(data)
        ),
        format!(
            "At sea only the {} can do anything about them, and it does whatever else it is shooting at. Every other ship, the biggest included, needs one or two beside it.",
            super::catalogue::ships_against_aircraft(data)
        ),
        format!(
            "A squadron on the ground is lost with its base, whether that is destroyed or captured. One in the air whose base is gone makes for your nearest other with room; with none, it circles for {} seconds in case a place comes free, and is lost.",
            shared::DITCH_SECONDS
        ),
        "Medium and Hard computer opponents fly too. They raid you where it costs you most, and put up guns of their own once they know that your squadrons can reach them.".to_owned(),
    ])
}

// ---------------------------------------------------------------------------
// Victory
// ---------------------------------------------------------------------------

/// A small number as its place in a row: 6 is "sixth".
fn ordinal(n: u32) -> String {
    const NAMES: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ];
    match n.checked_sub(1).and_then(|i| NAMES.get(i as usize)) {
        Some(name) => (*name).to_owned(),
        None => format!("{n}th"),
    }
}

fn victory() -> Page {
    let mut body = String::from(
        "<p>Choose a victory condition on the match settings screen or in the lobby. The last empire standing wins unless the <a href=\"combat.html#missiles\">final nuclear launch</a> has already committed the match to a draw. If you lose or resign while at least two rivals are still playing, choose <b>Keep Watching</b> to spectate until the match ends.</p>\n",
    );
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Condition</th><th>Rule</th></tr></thead>\n<tbody>\n");
    for condition in VictoryCondition::ALL {
        let detail = match condition {
            VictoryCondition::Capital => format!(
                "{}. You are out once your captured capital has finished assimilating, so you have {} seconds to take it back. The default.",
                condition.describe(),
                sim::ASSIMILATION_SECONDS
            ),
            VictoryCondition::Conquest => format!(
                "{}: once a city you lost has finished assimilating and you hold no other.",
                condition.describe()
            ),
            VictoryCondition::Territory => format!(
                "Hold {share}% of the settled land, with at least {cities} cities, for {minutes} minutes. Settled land is all the land inside anyone's borders. Everyone is told when an empire holds enough of it and sees the time run down. Rivals stop the countdown by taking a city or by settling more land themselves, and the next one starts from {minutes} minutes. Nobody wins this way before minute {earliest}: a countdown that starts early runs until then. A match with no opponents isn't won by land at all. A captured city's land counts at once, and the city once it has assimilated. The empires panel shows each empire's share. Losing every city still puts you out.",
                share = shared::TERRITORY_WIN_PERMILLE / 10,
                cities = shared::TERRITORY_CITIES,
                minutes = shared::TERRITORY_HOLD_SECONDS / 60,
                earliest = shared::TERRITORY_EARLIEST_SECONDS / 60
            ),
            VictoryCondition::Classic => format!(
                "Play against at least one rival to win. Keep your capital. You have {recapture} seconds to take it back. The last empire standing wins. You can also win by holding {share}% of settled land with {cities} settled cities, or by holding at least {lead} more finished, settled wonders than any remaining rival. Each empire has two public clocks. Each counts down from {minutes} minutes while its condition holds, pauses when it slips and resumes when it returns. Land is checked each second. To win by land you must hold the lead at or after minute {earliest}, even if you earned the time earlier. On a tie, last standing comes first, then land, then wonders. A solo game has no winner.",
                recapture = sim::ASSIMILATION_SECONDS,
                share = shared::TERRITORY_WIN_PERMILLE / 10,
                cities = shared::TERRITORY_CITIES,
                lead = shared::CLASSIC_WONDER_LEAD,
                minutes = shared::CLASSIC_HOLD_SECONDS / 60,
                earliest = shared::TERRITORY_EARLIEST_SECONDS / 60
            ),
            VictoryCondition::Wonders => format!(
                "The first empire to hold {wonders} <a href=\"wonders.html\">wonders</a> wins, at the moment its {nth} is finished. A city holds one wonder, so that takes {wonders} cities: your own, with <a href=\"technologies.html#civic\">Civic</a> research to allow them, or ones you capture. A wonder taken with a city counts once the city has assimilated. The empires panel shows how many each empire holds. Losing every city still puts you out.",
                wonders = shared::WONDERS_TO_WIN,
                nth = ordinal(shared::WONDERS_TO_WIN)
            ),
        };
        let _ = writeln!(
            body,
            "<tr><td class=\"name\" id=\"{}\">{}</td><td>{detail}</td></tr>",
            condition.label().to_lowercase(),
            condition.label()
        );
    }
    body.push_str("</tbody></table></div>\n");
    body.push_str("<h2 id=\"rules\">Custom rules</h2>\n<p>Choose <b>Match rules</b> in setup or in a lobby. Only the host changes lobby rules. Every empire plays by the same rules, including computer opponents.</p>\n");
    body.push_str("<p>The usual match runs from Ancient to Information. A later start gives you every earlier technology. Your starting age still has discoveries to make. The final age can be the same as the first. Allow at least Medieval for Territory or Classic and Enlightenment for Wonders so Civic research can open enough cities.</p>\n");
    body.push_str("<p>Standard stock is 200 food and 300 wood plus your empire’s bonus. Stocked adds 250 of each resource and Rich adds 500. Peace is off by default. Choose 5 or 10 minutes to build and move without attacks, attrition or captures. You can prepare missiles during peace and launch them once it ends. Fast economy doubles regular income and halves the time for research and age advances. Movement, training, construction and victory clocks keep their usual pace.</p>\n");
    body.push_str("<p>A player who is out loses their remaining cities to whoever took the last one, and everything else of theirs is removed.</p>\n");
    body.push_str("<h2 id=\"resign\">Resigning</h2>\n<p><b>Resign</b> on the pause menu gives the match up, after asking. You are out as if conquered, but with no conqueror nobody inherits your empire: your units and buildings are removed and your land is free again. A finished <a href=\"wonders.html\">wonder</a> is the one exception, since the world never loses one: it goes to the rival whose city is nearest. Resigning counts as a defeat in your match history. Computer opponents never resign.</p>\n");

    body.push_str("<h2 id=\"score\">Score</h2>\n<p>Shown in the empires panel. Hover a row for the breakdown.</p>\n<div class=\"table-wrap\"><table class=\"stats compact\">\n<tbody>\n");
    for (what, points) in [
        ("Each unit of population", score::PER_POPULATION.to_string()),
        (
            "Each soldier or warship, on top",
            score::PER_SOLDIER.to_string(),
        ),
        (
            "Resources spent on finished buildings",
            format!("1 per {}", score::SPENT_FOR_A_POINT),
        ),
        (
            "Income, per minute",
            format!("1 per {}", score::INCOME_FOR_A_POINT),
        ),
        (
            "Resources in store",
            format!("1 per {}", score::STORED_FOR_A_POINT),
        ),
        ("Each age advanced", score::PER_AGE.to_string()),
        ("Each technology", score::PER_TECHNOLOGY.to_string()),
    ] {
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{what}</td><td>{points}</td></tr>"
        );
    }
    body.push_str("</tbody></table></div>\n");
    Page {
        body,
        ..Page::new(
            "Victory",
            "How a Rise of Empires match is won, and how the score is counted.",
        )
    }
}

// ---------------------------------------------------------------------------
// Maps
// ---------------------------------------------------------------------------

fn maps(data: &Data) -> Page {
    let side = 2 * sim::WORLD_HALF_EXTENT as u32 + 1;
    let mut body = format!(
        "<p>Every match has a {side} × {side} tile map generated from the match seed. In solo setup, the preview shows the selected map with each empire’s starting city marked in its colour.</p>\n"
    );
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Map</th><th>Layout</th></tr></thead>\n<tbody>\n");
    for kind in MapKind::CHOICES {
        let layout = match kind {
            MapKind::Islands => "Each empire has an island of its own. Look for coves along the coast when choosing a landing site. This is the default map.",
            MapKind::EastWest => "A winding channel separates the western and eastern continents. It opens into a bay on each side.",
            MapKind::NorthSouth => "A winding channel with two broad bays separates the northern and southern continents.",
            MapKind::Riverlands => "A river with one or two sources flows to the sea. Its mouth can lie on any coast. Ships can sail upriver from the coast. Land units can walk around the sources or row across after you build a dockyard.",
            MapKind::InlandSea => "A broad ring of land surrounds a sea with one to four islands. March around the shore or take a ship across.",
            MapKind::TwinBays => "Two deep bays can open on the same coast, on neighbouring coasts or across the mainland from one another. Scout the ends of both bays to find a route inland.",
            MapKind::Open => "Open land.",
        };
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{}</td><td>{}</td></tr>",
            esc(kind.label()),
            esc(layout)
        );
    }
    body.push_str("</tbody></table></div>\n");

    body.push_str("<h2 id=\"starts\">Starting cities</h2>\n<p>Choose an opening on any map, including Islands. In multiplayer the host chooses for everyone. Random is the default.</p>\n");
    body.push_str(&list(&Opening::ALL.map(|opening| {
        format!(
            "<strong>{}</strong> — {}",
            esc(opening.label()),
            esc(opening.describe())
        )
    })));
    body.push_str("<p>On Islands, East–West and North–South, plan how to reach the sea even if you start inland. You’ll need a dockyard to cross the water.</p>\n");
    body.push_str(&list(&[
        format!(
            "Every start has a forest of {} trees and a mountain of {} peaks nearby.",
            data.start.forest, data.start.peaks
        ),
        format!(
            "Starts are placed at random, at least {} tiles apart and about equally far from their rivals. One with much less wood, stone or fish near it than the others gets more. The match seed decides who gets which.",
            tiles(shared::START_SPACING)
        ),
        format!(
            "Elsewhere, forests have {} to {} trees and mountains {} to {} peaks.",
            sim::scenario::WILD_TREES.0,
            sim::scenario::WILD_TREES.1,
            sim::scenario::WILD_PEAKS.0,
            sim::scenario::WILD_PEAKS.1
        ),
        "Fish are most plentiful along the coasts.".to_owned(),
    ]));

    let supplies = shared::Ruin::SUPPLIES;
    let _ = writeln!(
        body,
        "<h2 id=\"ruins\">Ancient ruins</h2>\n<p>Look beyond your borders for a pair of broken stone columns. Select a land unit and right-click the ruins. The first arrival finds up to {} food and {} wood, as much as fits in storage. Scouts on Explore can detour up to 24 steps to visit discovered ruins. Walls go around known ruins. A foundation over an undiscovered site clears it without a reward. A site searched by a rival out of sight stays on your map until you see it again.</p>",
        supplies.food, supplies.wood
    );

    body.push_str("<h2 id=\"climate\">Climate</h2>\n<p>Each map has temperate grassland, snow and desert, laid out from the seed. Temperate land always lies between snow and desert, and on an islands map each island is one climate. Climate is only looks: it never changes land, water, starts or resources.</p>\n");

    let _ = writeln!(
        body,
        "<h2 id=\"fog\">Fog of war</h2>\n<p>Fog hides unexplored ground. Explored land outside your sight appears dimmed. You can still see terrain and resources there, while enemy units and buildings stay hidden. Scouts are the quick way to uncover it. Whoever holds the {} sees the whole map, and once they lose it, all of it stays explored.</p>",
        name_of(data, BuildingType::Cosmodrome)
    );
    Page {
        body,
        ..Page::new(
            "Maps",
            "Explore all six Rise of Empires maps, Riverlands navigation, Inland and Waterside openings, climate and fog.",
        )
    }
}

// ---------------------------------------------------------------------------
// Opponents
// ---------------------------------------------------------------------------

fn opponents(data: &Data) -> Page {
    let mut body = format!(
        "<p>Up to {} computer opponents, at one difficulty. They play by the same rules as you, through the same orders, and get no free resources. Whom they lead is drawn anew for every match, from the empires nobody else has chosen and under either leader.</p>\n",
        shared::MAX_AI_OPPONENTS
    );
    body.push_str("<div class=\"table-wrap\"><table class=\"stats\">\n<thead><tr><th>Difficulty</th><th>Plays</th><th>First attack after</th></tr></thead>\n<tbody>\n");
    for difficulty in AiDifficulty::ALL {
        let profile = sim::systems::AiProfile::for_difficulty(difficulty);
        let mut extras = Vec::new();
        if profile.rides {
            extras.push("adds cavalry");
        }
        if profile.improves {
            extras.push("builds granaries, lumber mills and smelters");
        }
        if profile.expands {
            extras.push("researches Civic at a library to found more cities");
        }
        let tree = &sim::GameData::embedded().tech_tree;
        let ages = match tree.ages.iter().find(|age| age.order == profile.last_age) {
            Some(last) if last.order as usize == tree.ages.len() => {
                "goes up every age, fishes or trades for gold and keeps scholars".to_owned()
            }
            Some(last) if last.order > 1 => format!("goes up the ages as far as the {}", last.name),
            _ => String::new(),
        };
        if !ages.is_empty() {
            extras.push(&ages);
        }
        let wonders = match profile.wonders {
            0 => String::new(),
            1 => "raises a wonder".to_owned(),
            n => format!("raises up to {n} wonders"),
        };
        if !wonders.is_empty() {
            extras.push(&wonders);
        }
        let flies = match profile.squadrons * profile.airfields {
            0 => String::new(),
            n => format!("flies up to {n} squadrons"),
        };
        if !flies.is_empty() {
            extras.push(&flies);
        }
        let extras = if extras.is_empty() {
            String::new()
        } else {
            format!(" Also {}.", extras.join(", "))
        };
        let _ = writeln!(
            body,
            "<tr><td class=\"name\">{}</td><td>{}.{extras}</td><td>{}</td></tr>",
            difficulty.label(),
            difficulty.describe(),
            seconds(profile.first_attack as u32)
        );
    }
    body.push_str("</tbody></table></div>\n");
    body.push_str("<h2 id=\"styles\">How they play</h2>\n");
    body.push_str("<p>On Medium and Hard, an opponent plays in the style that suits its empire and its leader, and its first attack comes some minutes sooner or later than the time above. Hover over it in the empire standings to see which style it has.</p>\n");
    body.push_str("<ul>\n");
    let minutes = |strategy: Strategy| in_words(strategy.waits().unsigned_abs() as u32);
    for (strategy, description, bonuses) in [
        (
            Strategy::Expansionist,
            "Wants land: it founds its next city early, and on Medium one more than the others do. Its army is smaller than usual and sets out {minutes} minutes later. Watch the space between your borders.",
            "More cities, wider borders and better ships",
        ),
        (
            Strategy::Isolationist,
            "Stays at home for {minutes} minutes more, improves its city before its army and puts more citizens to work in it, and leaves a quarter of its soldiers at home when it attacks. Expect guards even while its army is away.",
            "Stronger cities, attrition, healing, and quicker building and research",
        ),
        (
            Strategy::Merchant,
            "Grows rich first: a small guard, the most citizens, and no war of its own for {minutes} minutes more. It trades between cities even with fishing grounds nearby, so look for its caravans, and don't leave it alone for long.",
            "Trade, tribute, taxation, gold and storage",
        ),
        (
            Strategy::Warmonger,
            "Goes to war first: it opens with half as many soldiers again and sets out {minutes} minutes sooner, with fewer citizens to pay for them. It works toward cavalry, so protect the sides of your army.",
            "Better soldiers and siege engines, and quicker training",
        ),
    ] {
        let leaders: Vec<String> = data
            .empires
            .iter()
            .flat_map(|empire| empire.leaders.iter().map(move |leader| (empire, leader)))
            .filter(|(empire, leader)| styles_of(data, empire, leader).contains(&strategy))
            .map(|(empire, leader)| {
                format!("<a href=\"{}\">{}</a>", empire_page(empire), esc(&leader.name))
            })
            .collect();
        let leaders: Vec<&str> = leaders.iter().map(String::as_str).collect();
        let suits = match and_list(&leaders) {
            nobody if nobody.is_empty() => nobody,
            leaders => format!(" It suits {leaders}."),
        };
        let _ = writeln!(
            body,
            "<li><b>{}</b> {} {bonuses} speak for it.{suits}</li>",
            strategy.label(),
            description.replace("{minutes}", &minutes(strategy)),
        );
    }
    body.push_str("</ul>\n<p>Several opponents share the styles out. The first four each have a different one, and any after them share them out again. They get the ones that suit them best together, so a leader may have to take another. Even opponents with the same style can differ in timing, army size and how they divide their workers.</p>\n<p>On Easy an army marches directly on a city. On Medium and Hard it runs after nobody on the way, makes for the town center past your farms, and fights whoever of your soldiers stands in between. There its archers and horsemen turn on your guards with as many of the infantry as it takes, and the rest take the city, so a few guards won't hold it. Everyone fit to fight comes along: while an army stands at your gates few guard its own cities, unless an Isolationist sent it. Up to the Medieval Age it stays at home, though, while an army about as large as its own is out, or has left the place it last saw it at, and turns back if it learns of one early on its way. Watch for horsemen coming around the side: they can raid a staffed workplace if it lacks defenders, then rejoin the main attack. A few soldiers near an exposed farm can deter a raid. Don't count on leading their guards into an ambush: on Medium and Hard they turn back a few tiles outside their border, and wait there for a while in case you return.</p>\n");
    let scouts = |level| sim::systems::AiProfile::for_difficulty(level).scouts;
    let _ = writeln!(
        body,
        "<p>The <a href=\"maps.html#fog\">fog of war</a> hides you from them as it hides them from you. An opponent knows what its own people and buildings see, your borders wherever it has been, and what everyone is told. It sends out scouts to find you ({} on Hard, {} on Medium and {} on Easy) and to come by your cities every few minutes, and for five minutes it remembers the soldiers it saw there. It attacks only a city it has found. Kill its scout and it goes without for a while.</p>",
        scouts(AiDifficulty::Hard),
        scouts(AiDifficulty::Medium),
        scouts(AiDifficulty::Easy),
    );
    body.push_str("<p>On Medium and Hard they train the soldiers that beat the ones they have seen, so an army of one kind won't last: archers will meet cavalry, cavalry will meet infantry and infantry will meet archers. What they haven't seen they can't answer. They also have more of the soldiers that their ruler makes stronger. And they keep pace with the largest army they have seen: Medium with four soldiers for every five of theirs, Hard with nearly as many.</p>\n");
    body.push_str("<p>On Medium and Hard, those who have become rich put up a castle. Their archers go into it when you come near with three soldiers or more, and nobody can hurt them there while it stands, so bring siege engines. Opponents can also guard gates and narrow approaches, send home the wounded of a large army and call an expedition back to defend the capital. On water maps they wait for most soldiers to get ashore before advancing.</p>\n");
    let ships = |level| sim::systems::AiProfile::for_difficulty(level).warships;
    let _ = writeln!(
        body,
        "<p>With every rival over the sea, or once they have seen a rival's warship, Hard opponents keep up to {} <a href=\"combat.html#warships\">warships</a> and Medium ones up to {}. They sink fishing boats, shoot at soldiers near the shore, and shell dockyards and cities there. They meet your ships if theirs are stronger there, and otherwise make for their port. With your ships off it, no fishing boat goes out. Soldiers on the water can't fight back but row as fast as warships sail, so a few ships sink only a few of them. Easy opponents build none, but once they have seen yours their soldiers row over together instead of one by one.</p>",
        ships(AiDifficulty::Hard),
        ships(AiDifficulty::Medium),
    );
    body.push_str("<p>A wall holds an army up, on every level, until it has broken through a piece of it: everybody near goes for the same one, and a few seconds are enough for eight soldiers. Keep soldiers behind it, best of all archers, who shoot over it. Soldiers can't fight from their boats, so where your beach is walled up they land beside your borders and come from there. An island with a wall along every beach keeps them out, but not their ships.</p>\n");
    body.push_str("<p>Medium and Hard opponents use <a href=\"combat.html#aircraft\">aircraft</a>. Their squadrons go where they cost you most and are shot at least: siege engines and warships, oil wells, universities and refineries. Guns by twos and threes keep them away, and so does a Destroyer beside your ships. They bomb only what they have seen. Once they have seen your airfield, or you have raided them, they put up guns where bombs would hurt them most.</p>\n");
    let _ = writeln!(
        body,
        "<p>In a match won by <a href=\"victory.html#wonders\">wonders</a>, an opponent that raises wonders goes for all {wonders}: one in every city of its that has room, each as soon as it can pay for one (it saves up only for its first), and one that founds cities goes on until it has {wonders}, its first one included.</p>",
        wonders = shared::WONDERS_TO_WIN
    );
    body.push_str("<p>What a <a href=\"wonders.html\">wonder requires</a> binds them too. An opponent lays a wonder it has everything for before a cheaper one it must work for, and works its way to the rest: farms, a library, a temple or a university in more of its cities, castles, the soldiers or scholars asked for, trade roads (a market in each trading city with room for one, then another caravan or a new route for one sharing a road), oil wells, and a wall along its capital's border, a stretch at a time.</p>\n");

    body.push_str("<h2 id=\"multiplayer\">Multiplayer</h2>\n<p>Choose Multiplayer on the main menu, host a lobby and share its code, or join one. Computer opponents can fill the other seats. Everyone in the lobby can chat there, and in the match with <kbd>Enter</kbd>. The server runs the match; the developer console is off.</p>\n");
    Page {
        body,
        ..Page::new(
            "Opponents",
            "Computer opponents and multiplayer in Rise of Empires.",
        )
    }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

fn keys(rows: &[(&str, &str)]) -> String {
    let mut html =
        String::from("<div class=\"table-wrap\"><table class=\"stats keys\">\n<tbody>\n");
    for (key, what) in rows {
        let _ = writeln!(html, "<tr><th scope=\"row\">{key}</th><td>{what}</td></tr>");
    }
    html.push_str("</tbody></table></div>\n");
    html
}

fn controls(data: &Data) -> Page {
    // Every building whose units come out (not a university's scholars).
    let rally = format!(
        "Set the rally point of {}; on the building itself, clear it",
        one_of(data, shared::BuildingDef::sends_units_out)
    );
    let mut body = String::new();
    body.push_str("<p>These are the keys the game starts with, as a US keyboard prints them. Settings, under Keys, lists every action and lets you give it another key. Esc, <kbd>Shift</kbd>, <kbd>Ctrl</kbd>, the arrows and the numbers stay as they are. The game goes by where a key is, so on a French keyboard <kbd>Z</kbd><kbd>Q</kbd><kbd>S</kbd><kbd>D</kbd> pan, and it names each key as yours prints it.</p>\n");
    body.push_str("<h2 id=\"mouse\">Mouse</h2>\n");
    body.push_str(&keys(&[
        ("Left click", "Select. A rival's unit or building can be selected to look at"),
        ("Drag", "Faint rings preview the units you will select. Buildings stay out of the selection. If the box holds both the army (soldiers, warships and scouts) and others (citizens, fishing boats, caravans), it takes whichever there are more of, the army on a tie"),
        ("<kbd>Shift</kbd> + drag", "Add the units in the box to the selection"),
        ("<kbd>Shift</kbd> + click", "Add to the selection"),
        ("Double-click a unit", "Select all your units of its kind in view, on the screen and not under a panel. <kbd>Ctrl</kbd> (or <kbd>⌘</kbd>) + click does the same. With <kbd>Shift</kbd> they join the selection. Buildings are selected one at a time"),
        ("Right click", "The pointer previews the action. Click open ground to move or an enemy to attack. Red brackets briefly mark the target. Citizens build, work and repair. Soldiers enter castles. Fishing boats fish, caravans trade with markets and cities, and merchants camp on rare resources"),
        ("Hold <kbd>Alt</kbd> or <kbd>Option</kbd>", "Inspect orders for the selected units. Gold shows a shared destination. Red shows a visible enemy they are fighting. The lines point to goals and units can take detours. Where orders wait, the lines go on through all of them"),
        ("Right drag", "Line the selection up in a formation where you pressed, facing the way you drag: hand-to-hand foot soldiers in front, then archers, then riders and vehicles, then siege engines and civilians. Rings on the ground show where each will stand"),
        ("Right click, building selected", rally.as_str()),
        ("Right click an enemy, airfield selected", "Raid it, on the map or the minimap"),
        ("Wheel", "Zoom"),
        ("Screen edge", "Pan. To pan down, rest the pointer on the strip of map just above a lower panel, or at the bottom edge where there is none: it starts after a moment, so the pointer can cross that strip on its way to a button. The panels themselves pan nothing down"),
        ("Minimap", "Click or drag to move the camera; right click to move the selection. A red ring pulses on it where you are under attack, and where a raid is heading"),
    ]));

    body.push_str("<h2 id=\"orders\">Orders</h2>\n");
    let waiting = format!(
        "Do it after what they are doing, instead of now: a right click, an attack-move, a patrol or exploring. Up to {} orders wait. Work that never ends, such as a farm, makes way at once. An order without <kbd>Shift</kbd> drops everything that waits",
        shared::MOST_WAITING
    );
    body.push_str(&keys(&[
        ("<kbd>Shift</kbd> + any order", waiting.as_str()),
        ("<kbd>Shift</kbd> while placing", "Keep the building or wall in hand. Each is laid and paid for as you click, and the builders put them up one after another"),
        (
            "<kbd>A</kbd>, then click",
            "Attack-move: fight whatever you meet on the way",
        ),
        (
            "<kbd>P</kbd>, then click",
            "Patrol: walk back and forth between where they stand and there",
        ),
        ("<kbd>S</kbd>", "Stop. With an airfield selected: call its squadrons home"),
        ("<kbd>E</kbd>", "Explore (scouts)"),
        (
            "<kbd>R</kbd>, then click",
            "Raid, with an airfield selected: bomb what is there. <kbd>Shift</kbd> + click sends one squadron and keeps aiming",
        ),
        (
            "<kbd>C</kbd>, then click",
            "Cover, with an airfield selected: keep enemy aircraft away from there",
        ),
        (
            "<kbd>Delete</kbd>",
            "Delete the selected units, to make room under the population cap (also the cross in the corner of the selection). Nothing is refunded",
        ),
        (
            "<kbd>Delete</kbd>, foundation selected",
            "Cancel it (also Cancel in its menu). What isn't built yet is paid back. Finished buildings are safe from the key",
        ),
        ("<kbd>Esc</kbd>", "Cancel, close the building catalog or a research tree, or pause. The pause menu saves a single-player match, at once with Quick Save or under a name, and loads a saved one"),
    ]));

    body.push_str("<h2 id=\"training\">Training</h2>\n");
    let queue = format!(
        "Cancel what is in it. The {} slots are under the units",
        in_words(shared::PRODUCTION_QUEUE_SIZE as u32)
    );
    body.push_str(&keys(&[
        ("<kbd>C</kbd>", "Citizen (city)"),
        ("<kbd>I</kbd> <kbd>H</kbd>", "Infantry, archer (barracks)"),
        (
            "<kbd>V</kbd> <kbd>M</kbd>",
            "Cavalry, mounted archer (stable)",
        ),
        ("<kbd>T</kbd> <kbd>N</kbd>", "Caravan, merchant (market)"),
        ("<kbd>Q</kbd>", "Squadron (airfield)"),
        (
            "Right click a unit's button",
            "Cancel one; its cost comes back",
        ),
        ("Right click a queue slot", queue.as_str()),
    ]));

    body.push_str("<h2 id=\"interface\">Interface</h2>\n");
    body.push_str(&keys(&[
        ("<kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd>, arrows", "Pan"),
        ("Idle buttons", "Under the minimap: click for the nearest idle unit, double-click for all of them"),
        ("<kbd>Ctrl</kbd> + <kbd>1</kbd>…<kbd>0</kbd>", "Make the selection that number's control group (<kbd>⌘</kbd> on a Mac works too). With <kbd>Shift</kbd> as well, add the selection to the group"),
        ("<kbd>1</kbd>…<kbd>0</kbd>", "Select that control group; press it twice quickly to go there. With <kbd>Shift</kbd>, add the group to the selection. Each group also has a tab above the menu"),
        ("<kbd>G</kbd>", "The goals panel: every goal, what it pays and how far along you are (or click the flag in the top right corner)"),
        ("<kbd>F3</kbd>", "Debug readout, with a reveal-map switch"),
        ("<kbd>Enter</kbd>", "Chat, in a multiplayer match: <kbd>Enter</kbd> again sends, <kbd>Esc</kbd> closes"),
        ("<kbd>~</kbd>", "Developer console, single-player only. <code>give gold 500</code>, <code>give all 1000</code>, <code>age 6</code> (or <code>age industrial</code>: that age, with all Library research up to it), <code>fog off</code> and <code>fog on</code> (the whole map shown, or the fog of war back), <code>help</code>"),
    ]));
    body.push_str("<p>Quick Battle on the main menu starts straight away with a random empire. Play Game lets you choose your empire, leader and colour, or load a saved match. In Match Setup, click the map to compare all six layouts. Choose the opening, opponents, difficulty, victory condition, building requirements and goals. After you start a custom game, Play Game remembers those choices on this device and rolls a fresh map. Select Change to pick another ruler.</p>\n");
    body.push_str("<p id=\"saving\">Save a skirmish from the pause menu and carry on from there or from Play Game. Quick Save and the five-minute autosave share one slot. Save under a name to keep a match. Turn Autosave off in Settings. The downloaded game keeps saves as files. The browser keeps them for the site. The tutorial and multiplayer matches can't be saved.</p>\n");
    body.push_str("<h2 id=\"campaign\">Conquest campaign</h2>\n\
        <p>Choose Conquest on the main menu to lead one empire across the world. Hold all nine crowns to win. The Conquest victory rule in a single skirmish still requires every city.</p>\n\
        <p>Click your army and hover over a reachable province to see the route. Click the province or drag the army there to review the order before committing. Drag the map away from the army to pan and scroll to zoom. You can move one army through friendly territory and attack once per turn. Nearby armies reinforce both sides. Spend tribute to recruit armies or fortify provinces.</p>\n\
        <p>Choose End turn to let your rivals act. Open Log to see what changed. If a rival invades, you can fight or let Auto defend decide the battle. Every three turns the world advances an age until Information. A battle begins in the world age and allows at most one advance. If the last missile ends it in a draw, the attack is spent. Both armies stay in place and the province stays as it was.</p>\n\
        <p>Choose Save on the map or Save Game in a paused battle to keep a checkpoint. Open Conquest again and choose Load for named saves or Continue for the latest automatic checkpoint. Campaign saves are separate from skirmishes.</p>\n");
    Page {
        body,
        ..Page::new("Controls", "Rise of Empires controls and hotkeys.")
    }
}
