//! The website's wiki, generated from the game's own data.
//!
//! Stats, costs, research and empires come from the same `.roe` files and
//! constants the sim uses, so the wiki cannot fall out of step with the
//! game. The rules pages are written here, with their numbers taken from
//! the code wherever the code has them.
//!
//! `scripts/build-site.sh` runs the `wiki` binary into `client/dist/wiki`.
//! Pages are flat (`wiki/<page>.html`), use `../style.css` and
//! `../wiki.css` from `site/`, and borrow portraits from the game build
//! under `../play/assets/`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use shared::{BuildingType, Culture, ResourceBundle, ResourceType, UnitType};

mod catalogue;
mod rules;

/// Sim ticks per second: the rate every client and server runs at, and the
/// one the data files' tick counts assume.
pub const TICKS_PER_SECOND: u32 = 20;

/// Team colour the wiki's portraits wear: player 1's default blue
/// (`render::TEAM_RGB[0]` in the client).
const PORTRAIT_TEAM: &str = "#5c92f0";

/// The generated wiki: file name (inside `wiki/`) to page.
pub struct Wiki {
    pub pages: BTreeMap<String, String>,
}

impl Wiki {
    /// Every page, from the data compiled into this build.
    pub fn build() -> Self {
        let data = Data::load();
        let mut wiki = Self {
            pages: BTreeMap::new(),
        };
        rules::add(&mut wiki, &data);
        catalogue::add(&mut wiki, &data);
        wiki
    }

    /// Write every page into `dir`, which is created if need be.
    pub fn write_to(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        for (name, html) in &self.pages {
            std::fs::write(dir.join(name), html)?;
        }
        Ok(())
    }

    fn add(&mut self, file: &str, page: Page) {
        let previous = self.pages.insert(file.to_owned(), page.render(file));
        assert!(previous.is_none(), "two wiki pages are called {file}");
    }
}

/// Everything the pages are made from.
pub(crate) struct Data {
    pub game: sim::GameData,
    pub empires: Vec<shared::EmpireDef>,
    /// What a player starts a match with.
    pub start: Start,
}

pub(crate) struct Start {
    pub resources: ResourceBundle,
    pub citizens: usize,
    pub forest: usize,
    pub peaks: usize,
}

impl Data {
    fn load() -> Self {
        let empire_data = sim::load_empire_data();
        let mut empires: Vec<shared::EmpireDef> =
            empire_data.all_empires().into_iter().cloned().collect();
        empires.sort_by(|a, b| a.name.cmp(&b.name));

        // Start a real match to see what a player gets.
        let setup = shared::SkirmishSetup::default();
        let (mut runtime, layout) = sim::SimRuntime::start_skirmish(TICKS_PER_SECOND, 1, &setup);
        runtime.step();
        let resources = runtime
            .get_snapshot()
            .and_then(|snapshot| snapshot.players.iter().find(|p| p.id == layout.player))
            .map(|player| player.resources)
            .expect("a new match has player 1");
        Self {
            game: sim::GameData::embedded(),
            empires,
            start: Start {
                resources,
                citizens: layout.citizens.len(),
                forest: layout.forest.len(),
                peaks: layout.stone.len(),
            },
        }
    }

    pub fn unit(&self, unit: UnitType) -> &sim::UnitDef {
        self.game
            .unit_defs
            .for_type(unit)
            .expect("validated game data defines every unit type")
    }

    pub fn building(&self, building: BuildingType) -> &shared::BuildingDef {
        self.game
            .building_defs
            .for_type(building)
            .expect("validated game data defines every building type")
    }
}

/// One page before it is wrapped in the site's frame.
pub(crate) struct Page {
    pub title: String,
    /// One line for search engines and link previews.
    pub summary: String,
    /// Where it sits: the section page above it, if any (file, title).
    pub parent: Option<(&'static str, &'static str)>,
    /// What the page is about, in a sentence or two under its title.
    pub lead: Option<String>,
    /// The painting behind its title, one of `PAINTINGS`. A page without one
    /// takes its section's.
    pub painting: Option<&'static str>,
    pub body: String,
}

impl Page {
    pub fn new(title: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            summary: summary.into(),
            parent: None,
            lead: None,
            painting: None,
            body: String::new(),
        }
    }

    pub fn under(mut self, file: &'static str, title: &'static str) -> Self {
        self.parent = Some((file, title));
        self
    }

    fn render(&self, file: &str) -> String {
        let mut crumbs = String::from(r#"<a href="index.html">Wiki</a>"#);
        if let Some((parent, title)) = self.parent {
            let _ = write!(crumbs, r#" / <a href="{parent}">{}</a>"#, esc(title));
        }
        let section = self.parent.map_or(file, |(parent, _)| parent);
        let painting = self.painting.unwrap_or_else(|| painting(section));
        let lead = self
            .lead
            .as_ref()
            .map(|lead| format!("\n            <p class=\"lead\">{}</p>", esc(lead)))
            .unwrap_or_default();
        let crumbs = if file == "index.html" {
            String::new()
        } else {
            format!("\n            <p class=\"crumbs\">{crumbs}</p>")
        };
        let side = side_nav(file, self.parent.map(|(parent, _)| parent));
        let title = if file == "index.html" {
            "Rise of Empires wiki".to_owned()
        } else {
            format!("{} · Rise of Empires wiki", self.title)
        };
        format!(
            r##"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{title}</title>
    <meta name="description" content="{summary}">
    <link rel="icon" href="../play/assets/favicon.ico">
    <link rel="stylesheet" href="../style.css">
    <link rel="stylesheet" href="../wiki.css">
</head>
<body class="wiki">
    <header class="topbar">
        <a class="brand" href="../" aria-label="Rise of Empires, home">
            <img class="brand-crest" src="../img/crest.svg" alt="" width="56" height="22">
            <span>Rise <small>of</small> Empires</span>
        </a>
        <nav aria-label="Site">
            <a href="index.html" aria-current="page">Wiki</a>
            <a href="../#download">Download</a>
            <a href="https://github.com/Nikolay-Pomytkin/rise-of-empires">GitHub</a>
            <a class="nav-play" href="../play/">Play</a>
        </nav>
    </header>
    <main>
        <header class="banner">
            <picture><source media="(max-width: 640px)" srcset="../img/{painting}-small.webp"><img class="paint" src="../img/{painting}-banner.webp" alt="" width="1600" height="625"></picture>{crumbs}
            <h1>{heading}</h1>{lead}
        </header>
        <nav class="wiki-side" aria-label="Wiki">
{side}        </nav>
        <div class="wiki-main">
{body}
        </div>
    </main>
    <footer>
        <p>Generated from the game's data files. <a href="https://github.com/Nikolay-Pomytkin/rise-of-empires">Source on GitHub</a> &middot; <a href="../terms/#licensing">Licensing</a></p>
    </footer>
</body>
</html>
"##,
            title = esc(&title),
            heading = esc(&self.title),
            summary = esc(&self.summary),
            body = self.body,
        )
    }
}

/// The paintings `site/img` has a `-banner` and a `-small` picture of.
#[cfg(test)]
const PAINTINGS: [&str; 6] = ["thebes", "rome", "lantern", "harbor", "express", "terrace"];

/// The painting behind the titles of a section's pages.
fn painting(section: &str) -> &'static str {
    match section {
        "economy.html" | "buildings.html" => "thebes",
        "combat.html" | "victory.html" | "units.html" | "empires.html" => "rome",
        "rares.html" | "opponents.html" => "lantern",
        "technologies.html" => "express",
        "goals.html" | "controls.html" => "terrace",
        _ => "harbor",
    }
}

/// The wiki's sections, in the bar under a page's title and on the main page.
pub(crate) const SECTIONS: [(&str, &str); 12] = [
    ("economy.html", "Economy"),
    ("rares.html", "Rare resources"),
    ("goals.html", "Goals"),
    ("combat.html", "Combat"),
    ("victory.html", "Victory"),
    ("maps.html", "Maps"),
    ("units.html", "Units"),
    ("buildings.html", "Buildings"),
    ("technologies.html", "Ages and technologies"),
    ("empires.html", "Empires"),
    ("opponents.html", "Opponents"),
    ("controls.html", "Controls"),
];

fn side_nav(file: &str, parent: Option<&str>) -> String {
    let mut html = String::from("            <ul>\n");
    let mut item = |href: &str, title: &str| {
        let current = if href == file || Some(href) == parent {
            r#" aria-current="page""#
        } else {
            ""
        };
        let _ = writeln!(
            html,
            r#"                <li><a href="{href}"{current}>{}</a></li>"#,
            esc(title)
        );
    };
    item("index.html", "Main page");
    for (href, title) in SECTIONS {
        item(href, title);
    }
    html.push_str("            </ul>\n");
    html
}

/// HTML-escape text.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Ticks as seconds: "21 s", "2.5 s", "1 min 15 s".
pub(crate) fn seconds(ticks: u32) -> String {
    let tenths = (ticks * 10 + TICKS_PER_SECOND / 2) / TICKS_PER_SECOND;
    if tenths >= 600 {
        let whole = tenths / 10;
        let (minutes, rest) = (whole / 60, whole % 60);
        return if rest == 0 {
            format!("{minutes} min")
        } else {
            format!("{minutes} min {rest} s")
        };
    }
    if tenths.is_multiple_of(10) {
        format!("{} s", tenths / 10)
    } else {
        format!("{}.{} s", tenths / 10, tenths % 10)
    }
}

/// How many cities the player can found before researching Civic.
pub(crate) fn base_city_limit() -> String {
    match shared::BASE_CITY_LIMIT {
        1 => "one city".to_owned(),
        n => format!("{n} cities"),
    }
}

/// A tile count from the data: "7", "2.5".
pub(crate) fn tiles(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

/// Capitalised resource name.
pub(crate) fn resource_name(resource: ResourceType) -> &'static str {
    match resource {
        ResourceType::Food => "Food",
        ResourceType::Wood => "Wood",
        ResourceType::Stone => "Stone",
        ResourceType::Gold => "Gold",
        ResourceType::Knowledge => "Knowledge",
        ResourceType::Oil => "Oil",
    }
}

/// A price, each resource with its icon colour: "60 food 20 wood", or
/// "Free".
pub(crate) fn cost(bundle: &ResourceBundle) -> String {
    let parts: Vec<String> = ResourceType::ALL
        .into_iter()
        .filter(|resource| bundle.get(*resource) > 0)
        .map(|resource| {
            format!(
                r#"<span class="res res-{word}">{amount}&nbsp;{word}</span>"#,
                word = resource.word(),
                amount = bundle.get(resource)
            )
        })
        .collect();
    if parts.is_empty() {
        "Free".to_owned()
    } else {
        parts.join(" ")
    }
}

/// Wiki file name for a unit.
pub(crate) fn unit_page(unit: UnitType) -> &'static str {
    match unit {
        UnitType::Citizen => "citizen.html",
        UnitType::Infantry => "infantry.html",
        UnitType::FishingBoat => "fishing-boat.html",
        UnitType::Warship => "galley.html",
        UnitType::HeavyWarship => "heavy-warship.html",
        UnitType::Scholar => "scholar.html",
        UnitType::Scout => "scout.html",
        UnitType::Archer => "archer.html",
        UnitType::Cavalry => "cavalry.html",
        UnitType::MountedArcher => "mounted-archer.html",
        UnitType::Catapult => "catapult.html",
        UnitType::Trebuchet => "trebuchet.html",
        UnitType::Caravan => "caravan.html",
        UnitType::Merchant => "merchant.html",
        UnitType::Squadron => "squadron.html",
    }
}

/// Wiki file name for a building.
pub(crate) fn building_page(building: BuildingType) -> &'static str {
    match building {
        BuildingType::TownCenter => "town-center.html",
        BuildingType::Barracks => "barracks.html",
        BuildingType::Farm => "farm.html",
        BuildingType::LumberCamp => "lumber-camp.html",
        BuildingType::Mine => "mine.html",
        BuildingType::Library => "library.html",
        BuildingType::Granary => "granary.html",
        BuildingType::LumberMill => "lumber-mill.html",
        BuildingType::Smelter => "smelter.html",
        BuildingType::Dockyard => "dockyard.html",
        BuildingType::University => "university.html",
        BuildingType::Stable => "stable.html",
        BuildingType::SiegeFactory => "siege-factory.html",
        BuildingType::HangingGardens => "hanging-gardens.html",
        BuildingType::GreatLibrary => "great-library.html",
        BuildingType::Colossus => "colossus.html",
        BuildingType::GreatPyramid => "great-pyramid.html",
        BuildingType::TerracottaArmy => "terracotta-army.html",
        BuildingType::GreatWall => "great-wall.html",
        BuildingType::HagiaSophia => "hagia-sophia.html",
        BuildingType::TajMahal => "taj-mahal.html",
        BuildingType::GrandBazaar => "grand-bazaar.html",
        BuildingType::RoyalObservatory => "royal-observatory.html",
        BuildingType::Versailles => "versailles.html",
        BuildingType::EiffelTower => "eiffel-tower.html",
        BuildingType::StatueOfLiberty => "statue-of-liberty.html",
        BuildingType::HooverDam => "hoover-dam.html",
        BuildingType::Kremlin => "kremlin.html",
        BuildingType::HadronCollider => "hadron-collider.html",
        BuildingType::Cosmodrome => "cosmodrome.html",
        BuildingType::OilWell => "oil-well.html",
        BuildingType::Castle => "castle.html",
        BuildingType::Market => "market.html",
        BuildingType::Temple => "temple.html",
        BuildingType::Refinery => "refinery.html",
        BuildingType::Wall => "wall.html",
        BuildingType::Gate => "gate.html",
        BuildingType::Airfield => "airfield.html",
        BuildingType::AntiAirGun => "anti-air-gun.html",
        BuildingType::MissileSilo => "missile-silo.html",
    }
}

/// Portrait name for a unit (`client/src/render/art.rs`), and whether each
/// culture has its own.
pub(crate) fn unit_art(unit: UnitType) -> (&'static str, bool) {
    match unit {
        UnitType::Citizen => ("citizen", true),
        UnitType::Scholar => ("scholar", true),
        UnitType::Infantry => ("infantry", false),
        UnitType::FishingBoat => ("fishing_boat", false),
        // The catalogue lists the Trireme and War Galley as first trained.
        UnitType::Warship => ("warship_ancient", false),
        UnitType::HeavyWarship => ("heavy_warship_ancient", false),
        UnitType::Scout => ("scout", false),
        UnitType::Archer => ("archer", false),
        UnitType::Cavalry => ("cavalry", false),
        UnitType::MountedArcher => ("mounted_archer", false),
        UnitType::Catapult => ("catapult", false),
        UnitType::Trebuchet => ("trebuchet", false),
        UnitType::Caravan => ("caravan", false),
        UnitType::Merchant => ("merchant", false),
        UnitType::Squadron => ("squadron_industrial", false),
    }
}

/// Portrait name for a building (`building_art` in the client, whose
/// dockyard sprite names a side; its portrait does not).
pub(crate) fn building_art(building: BuildingType) -> &'static str {
    match building {
        BuildingType::TownCenter => "town_center",
        BuildingType::Barracks => "barracks",
        BuildingType::Farm => "farm",
        BuildingType::LumberCamp => "lumber_camp",
        BuildingType::Mine => "mine",
        BuildingType::Library => "library",
        BuildingType::Granary => "granary",
        BuildingType::LumberMill => "lumber_mill",
        BuildingType::Smelter => "smelter",
        BuildingType::Dockyard => "dockyard",
        BuildingType::University => "university",
        BuildingType::Stable => "stable",
        BuildingType::SiegeFactory => "siege_factory",
        BuildingType::HangingGardens => "hanging_gardens",
        BuildingType::GreatLibrary => "great_library",
        BuildingType::Colossus => "colossus",
        BuildingType::GreatPyramid => "great_pyramid",
        BuildingType::TerracottaArmy => "terracotta_army",
        BuildingType::GreatWall => "great_wall",
        BuildingType::HagiaSophia => "hagia_sophia",
        BuildingType::TajMahal => "taj_mahal",
        BuildingType::GrandBazaar => "grand_bazaar",
        BuildingType::RoyalObservatory => "royal_observatory",
        BuildingType::Versailles => "versailles",
        BuildingType::EiffelTower => "eiffel_tower",
        BuildingType::StatueOfLiberty => "statue_of_liberty",
        BuildingType::HooverDam => "hoover_dam",
        BuildingType::Kremlin => "kremlin",
        BuildingType::HadronCollider => "hadron_collider",
        BuildingType::Cosmodrome => "cosmodrome",
        BuildingType::OilWell => "oil_well",
        BuildingType::Castle => "castle",
        BuildingType::Market => "market",
        BuildingType::Temple => "temple",
        BuildingType::Refinery => "refinery",
        BuildingType::Wall => "wall",
        BuildingType::Gate => "gate",
        BuildingType::Airfield => "airfield",
        BuildingType::AntiAirGun => "anti_air_gun",
        BuildingType::MissileSilo => "missile_silo",
    }
}

/// An art name in one culture: European art has none of a suffix.
pub(crate) fn in_culture(name: &str, culture: Culture) -> String {
    match culture {
        Culture::European => name.to_owned(),
        other => format!("{name}_{}", other.key()),
    }
}

pub(crate) fn culture_name(culture: Culture) -> &'static str {
    match culture {
        Culture::European => "European",
        Culture::Mediterranean => "Mediterranean",
        Culture::Asian => "Asian",
    }
}

/// Where the game build keeps its portraits, from a wiki page.
const PORTRAITS: &str = "../play/assets/sprites/portraits";

/// A portrait in the team colour: the base layer, and the grey team layer
/// tinted by multiplying, as the game draws it.
pub(crate) fn portrait(art: &str, alt: &str, class: &str) -> String {
    let base = format!("{PORTRAITS}/{art}_base.png");
    let team = format!("{PORTRAITS}/{art}_team.png");
    format!(
        r#"<span class="portrait {class}" style="--team:{PORTRAIT_TEAM}"><img src="{base}" alt="{alt}" width="192" height="192" loading="lazy"><img class="team" src="{team}" alt="" loading="lazy"><span class="tint" style="--mask:url('{team}')"></span></span>"#,
        alt = esc(alt),
    )
}

/// A plain portrait (a leader's), which has no team layer.
pub(crate) fn plain_portrait(art: &str, alt: &str, class: &str) -> String {
    format!(
        r#"<img class="{class}" src="{PORTRAITS}/{art}.png" alt="{alt}" width="192" height="192" loading="lazy">"#,
        alt = esc(alt),
    )
}

/// Every portrait file a page refers to, relative to the portraits folder.
#[cfg(test)]
fn portraits_used(html: &str) -> Vec<String> {
    let marker = format!("{PORTRAITS}/");
    html.match_indices(&marker)
        .map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            rest[..rest.find(['"', '\'']).unwrap_or(rest.len())].to_owned()
        })
        .collect()
}

/// An infobox: a picture, then label and value rows.
pub(crate) fn infobox(picture: &str, rows: &[(&str, String)]) -> String {
    let mut html = format!("<aside class=\"infobox\">\n{picture}\n<table>\n");
    for (label, value) in rows {
        if value.is_empty() {
            continue;
        }
        let _ = writeln!(html, "<tr><th>{label}</th><td>{value}</td></tr>");
    }
    html.push_str("</table>\n</aside>\n");
    html
}

/// A navbox at the foot of a page: every page of a kind, as links.
pub(crate) fn navbox(title: &str, href: &str, links: &[(String, String)], current: &str) -> String {
    let mut html = format!(
        "<nav class=\"navbox\" aria-label=\"{0}\">\n<p class=\"navbox-title\"><a href=\"{href}\">{0}</a></p>\n<ul>\n",
        esc(title)
    );
    for (file, name) in links {
        if file == current {
            let _ = writeln!(html, "<li><strong>{}</strong></li>", esc(name));
        } else {
            let _ = writeln!(html, "<li><a href=\"{file}\">{}</a></li>", esc(name));
        }
    }
    html.push_str("</ul>\n</nav>\n");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wiki() -> &'static Wiki {
        static WIKI: std::sync::OnceLock<Wiki> = std::sync::OnceLock::new();
        WIKI.get_or_init(Wiki::build)
    }

    fn hrefs(html: &str) -> Vec<&str> {
        html.match_indices("href=\"")
            .map(|(at, _)| {
                let rest = &html[at + 6..];
                &rest[..rest.find('"').unwrap()]
            })
            .collect()
    }

    #[test]
    fn every_link_inside_the_wiki_leads_to_a_page_and_anchor() {
        let wiki = wiki();
        for (file, html) in &wiki.pages {
            for href in hrefs(html) {
                if href.starts_with("http") || href.starts_with("../") {
                    continue;
                }
                let (target, anchor) = href.split_once('#').unwrap_or((href, ""));
                let target = if target.is_empty() {
                    file.as_str()
                } else {
                    target
                };
                let page = wiki
                    .pages
                    .get(target)
                    .unwrap_or_else(|| panic!("{file} links to {href}, which is no page"));
                if !anchor.is_empty() {
                    assert!(
                        page.contains(&format!("id=\"{anchor}\"")),
                        "{file} links to {href}, which has no such anchor"
                    );
                }
            }
        }
    }

    #[test]
    fn every_portrait_a_page_shows_is_in_the_game_build() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/assets/sprites/portraits");
        for (file, html) in &wiki().pages {
            for art in portraits_used(html) {
                assert!(
                    dir.join(&art).is_file(),
                    "{file} shows {art}, which is missing"
                );
            }
        }
    }

    #[test]
    fn every_picture_of_the_sites_own_is_there() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../site/img");
        for painting in PAINTINGS {
            for size in ["banner", "small"] {
                assert!(site.join(format!("{painting}-{size}.webp")).is_file());
            }
        }
        for (file, html) in &wiki().pages {
            let pictures: Vec<&str> = html
                .split("\"../img/")
                .skip(1)
                .map(|rest| &rest[..rest.find('"').unwrap()])
                .collect();
            assert!(pictures.len() >= 3, "{file} has no painting");
            for picture in pictures {
                assert!(site.join(picture).is_file(), "{file} shows {picture}");
            }
        }
    }

    #[test]
    fn every_unit_building_and_empire_has_a_page() {
        let pages = &wiki().pages;
        for unit in UnitType::ALL {
            assert!(pages.contains_key(unit_page(unit)), "{unit:?}");
        }
        for building in BuildingType::ALL {
            assert!(pages.contains_key(building_page(building)), "{building:?}");
        }
        for empire in &Data::load().empires {
            assert!(
                pages.contains_key(&catalogue::empire_page(empire)),
                "{}",
                empire.name
            );
        }
        for (file, _) in SECTIONS {
            assert!(pages.contains_key(file), "{file}");
        }
    }

    #[test]
    fn every_signature_is_explained_on_its_empire_and_unit_pages() {
        let (data, pages) = (Data::load(), &wiki().pages);
        for empire in &data.empires {
            let defs = data.game.unit_defs.signatures(&empire.id);
            assert_eq!(defs.len(), 2);
            for (spec, def) in empire.unique_units.iter().zip(defs) {
                let base = data
                    .game
                    .unit_defs
                    .for_tier(def.unit_type, def.tier)
                    .unwrap();
                for page in [
                    &pages["empires.html"],
                    &pages[&catalogue::empire_page(empire)],
                    &pages[unit_page(def.unit_type)],
                ] {
                    assert!(page.contains(&esc(&def.name)));
                    assert!(page.contains(&format!("Replaces {}", esc(&base.name))));
                    assert!(page.contains(&esc(&spec.description)));
                    assert!(page.contains(&format!("{}_base.png", spec.art.key())));
                    assert!(page.contains(&format!("{}_team.png", spec.art.key())));
                }
            }
        }
    }

    #[test]
    fn every_leader_is_named_with_the_style_they_play_in() {
        let (data, pages) = (Data::load(), &wiki().pages);
        let opponents = &pages["opponents.html"];
        for empire in &data.empires {
            let page = &pages[&catalogue::empire_page(empire)];
            for leader in &empire.leaders {
                let name = esc(&leader.name);
                let styles = catalogue::styles_of(&data, empire, leader);
                // "Victoria as a Merchant", on the empire's page, or "Augustus
                // as an Expansionist or an Isolationist" if both suit as well.
                let says = format!("{name} as {}", catalogue::a_style(&styles));
                assert!(page.contains(&says), "{says}");
                for style in styles {
                    let label = style.label();
                    // And under each style, on the page about opponents.
                    let line = format!("<li><b>{label}</b>");
                    let line = opponents.lines().find(|l| l.starts_with(&line));
                    assert!(line.unwrap().contains(&format!(">{name}</a>")), "{name}");
                }
            }
        }
        assert!(pages["french.html"].contains("Napoleon as a Warmonger"));
        assert!(pages["chinese.html"].contains("Qin Shi Huang as an Isolationist"));
    }

    #[test]
    fn a_missile_silo_links_the_shared_limit_to_the_draw() {
        let pages = &wiki().pages;
        let silo = &pages[building_page(BuildingType::MissileSilo)];
        assert!(silo.contains("General Staff"));
        assert!(silo.contains("combat.html#missiles"));
        assert!(portraits_used(silo)
            .iter()
            .any(|f| f == "missile_silo_base.png"));
        assert!(pages["combat.html"].contains("End match"));
        assert!(pages["victory.html"].contains("combat.html#missiles"));
    }

    #[test]
    fn what_looks_the_same_in_every_culture_shows_its_ages_instead() {
        let pages = &wiki().pages;
        for building in [BuildingType::Airfield, BuildingType::AntiAirGun] {
            let art = building_art(building);
            let used = portraits_used(&pages[building_page(building)]);
            for look in ["", "_modern"] {
                assert!(used.contains(&format!("{art}{look}_base.png")), "{art}");
            }
            // An empire's own looks are on its page, and this is none of them.
            let empire = portraits_used(&pages["chinese.html"]);
            assert!(!empire.iter().any(|file| file.starts_with(art)), "{art}");
        }
    }

    #[test]
    fn the_main_page_says_what_every_section_is_about() {
        let main = &wiki().pages["index.html"];
        assert_eq!(main.matches("class=\"portal\"").count(), SECTIONS.len());
        assert!(
            !main.contains("<span class=\"portal-sub\"></span>"),
            "a section has no line under its title"
        );
    }

    #[test]
    fn the_dockyard_names_everyone_who_rows_and_nobody_who_doesnt() {
        let data = Data::load();
        let page = &wiki().pages[building_page(BuildingType::Dockyard)];
        let line = page
            .lines()
            .find(|line| line.contains("can row across water"))
            .expect("the dockyard's note");
        // Every land unit is named; a ship is not, it only sails, nor are
        // aircraft, which fly.
        for unit in UnitType::ALL {
            let rows = data.unit(unit).domain == shared::Domain::Land;
            assert_eq!(line.contains(unit.line()), rows, "{unit:?}: {line}");
        }
    }

    #[test]
    fn aircraft_are_told_apart_from_what_walks_and_sails() {
        let pages = &wiki().pages;
        let squadron = &pages[unit_page(UnitType::Squadron)];
        for wanted in [
            "3 bombs of 100",
            "90 tiles from its base",
            "10 oil a flight",
            "Takes off from its base",
            "Fighter-Bomber Squadron",
        ] {
            assert!(squadron.contains(wanted), "{wanted}");
        }
        assert!(!squadron.contains("rows across water"));
        // No bonus of nothing, and nobody who can't hit it is said to.
        assert!(!squadron.contains("+0%"));
        assert!(!pages["combat.html"].contains("+0%"));
        let hits_it = |name: &str| squadron.contains(&format!("{name}</a> ("));
        for name in ["Rifleman", "Machine Gunner", "Dragoon", "Armoured Car"] {
            assert!(hits_it(name), "{name} shoots at aircraft");
        }
        assert!(!hits_it("Pikeman"));
        // One ship of all has guns for it, and nobody says so of another.
        let ship = format!(
            "the <a href=\"{}\">Destroyer</a>, and other",
            unit_page(UnitType::Warship)
        );
        assert!(squadron.contains(&ship));
        let destroyer = "Once it is a Destroyer it has guns for";
        for unit in UnitType::ALL {
            let says = pages[unit_page(unit)].contains(destroyer);
            assert_eq!(says, unit == UnitType::Warship, "{unit:?}");
        }
        // Their own pages say so too, tier by tier, and nobody else's.
        let says =
            "once it is a Rifleman (75% of its attack) or Machine Gunner (150% of its attack)";
        assert!(pages[unit_page(UnitType::Archer)].contains(says));
        assert!(!pages[unit_page(UnitType::Infantry)].contains("#aircraft"));
        // The gun says what it does in each age, and the rules what stops a
        // raid and what bombs can't do.
        let gun = &pages[building_page(BuildingType::AntiAirGun)];
        assert!(gun.contains("40 attack") && gun.contains("70 attack from the Modern Age"));
        let rules = &pages["combat.html"];
        assert!(rules.contains("id=\"aircraft\""));
        assert!(rules.contains("never bring a city below 25% of its hit points"));
        // Its upgrade is in the Modern Age, one era on from its first.
        let row = squadron
            .lines()
            .find(|line| line.contains("<tr><td class=\"name\">Fighter-Bomber Squadron"))
            .expect("a row for its second tier");
        assert!(row.contains("<td>Modern</td>"), "{row}");
    }

    #[test]
    fn times_read_as_people_say_them() {
        assert_eq!(seconds(50), "2.5 s");
        assert_eq!(seconds(400), "20 s");
        assert_eq!(seconds(1200), "1 min");
        assert_eq!(seconds(1500), "1 min 15 s");
        assert_eq!(tiles(7.0), "7");
        assert_eq!(tiles(0.5), "0.5");
    }
}
