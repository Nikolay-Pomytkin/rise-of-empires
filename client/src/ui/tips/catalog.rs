//! Match tips in the order saved by `Settings::next_tip`. Append new tips
//! so existing players keep their place.

use shared::{BuildingType, UnitType};

use crate::ui::main_menu::Scene;

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Building(BuildingType),
    Unit(UnitType, u8),
}

pub(super) struct Tip {
    pub(super) title: &'static str,
    /// The first paragraph, with the middle span emphasized. A key the
    /// player can change is named by what it does (`Keys::fill`).
    pub(super) lead: [&'static str; 3],
    pub(super) detail: &'static str,
    pub(super) scene: Scene,
    pub(super) icon: Icon,
}

pub(super) const TIPS: &[Tip] = &[
    Tip {
        title: "Citizens",
        lead: ["Assign ", "citizens", " to farms, lumber camps and mines."],
        detail: "Idle citizens look for work nearby. Click the left button below the minimap to \
                 find one still waiting.",
        scene: Scene::Thebes,
        icon: Icon::Unit(UnitType::Citizen, 1),
    },
    Tip {
        title: "City borders",
        lead: [
            "Build inside your ",
            "borders",
            ". Most buildings also need their center inside a dashed city circle.",
        ],
        detail: "Research Civic at a library to found more cities and expand your territory.",
        scene: Scene::Rome,
        icon: Icon::Building(BuildingType::TownCenter),
    },
    Tip {
        title: "Growing a city",
        lead: [
            "From the Medieval Age, complete ",
            "five different building types",
            " inside a city’s circle to make it a Large City.",
        ],
        detail: "From the Industrial Age, nine types make a Major City. Walls, gates and town \
                 centers don’t count.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::TownCenter),
    },
    Tip {
        title: "Advancing an age",
        lead: [
            "At a library, complete the current level of ",
            "three of the four tracks",
            " to unlock the next age.",
        ],
        detail: "You can catch up on a skipped track later. City improvements are optional. \
                 Build a second library to run two projects at once.",
        scene: Scene::Terrace,
        icon: Icon::Building(BuildingType::Library),
    },
    Tip {
        title: "Resource storage",
        lead: [
            "You lose any income above your ",
            "storage limit",
            ". Spend resources before your stores fill up.",
        ],
        detail: "Research Commerce or advance an age to make room for more.",
        scene: Scene::Thebes,
        icon: Icon::Building(BuildingType::Granary),
    },
    Tip {
        title: "Local production",
        lead: [
            "Build a ",
            "granary",
            " in a farming city to increase its food output.",
        ],
        detail: "Lumber mills boost wood production and smelters boost mining in their own cities.",
        scene: Scene::Express,
        icon: Icon::Building(BuildingType::Smelter),
    },
    Tip {
        title: "Gold and trade",
        lead: [
            "Train a ",
            "caravan",
            " at a market to earn gold on each trip between two of your cities.",
        ],
        detail: "Each settled city supports one caravan. Select a caravan to see your trade routes in red.",
        scene: Scene::Lantern,
        icon: Icon::Unit(UnitType::Caravan, 1),
    },
    Tip {
        title: "Market prices",
        lead: [
            "All players share ",
            "market prices",
            ". Buying a resource raises its price and selling it lowers the price.",
        ],
        detail: "Sell what your rivals are buying to earn more gold.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::Market),
    },
    Tip {
        title: "Rare resources",
        lead: [
            "Train a ",
            "merchant",
            " at a market, then right-click a rare resource site.",
        ],
        detail: "Each empire can send one merchant per site. You get the bonus while your merchant \
                 camps there. Some resources appear in later ages.",
        scene: Scene::Thebes,
        icon: Icon::Unit(UnitType::Merchant, 1),
    },
    Tip {
        title: "Trade roads",
        lead: [
            "Roads form around buildings and lead to your cities. Units ",
            "move faster",
            " on them.",
        ],
        detail: "A caravan opens a trade road on its first overland trip between two cities and \
                 follows it on later trips.",
        scene: Scene::Express,
        icon: Icon::Unit(UnitType::Caravan, 1),
    },
    Tip {
        title: "Scouting",
        lead: [
            "Select a scout and press ",
            "{explore}",
            " to explore automatically.",
        ],
        detail: "Scouts can reveal fish, forests and mountains beyond your borders, as well as \
                 rival cities.",
        scene: Scene::Thebes,
        icon: Icon::Unit(UnitType::Scout, 2),
    },
    Tip {
        title: "Unit counters",
        lead: [
            "Each soldier has strengths and weaknesses. Train a ",
            "mixed army",
            " so one enemy unit type can’t counter your entire force.",
        ],
        detail: "The Units page in the wiki lists each matchup.",
        scene: Scene::Rome,
        icon: Icon::Unit(UnitType::Infantry, 2),
    },
    Tip {
        title: "Attack move",
        lead: [
            "Tap ",
            "{attack_move}",
            ", then left-click a destination. Your soldiers will fight enemies along the way.",
        ],
        detail: "Right-click an enemy to focus on that target instead.",
        scene: Scene::Rome,
        icon: Icon::Unit(UnitType::Infantry, 4),
    },
    Tip {
        title: "Patrols and stances",
        lead: [
            "Press ",
            "{patrol}",
            ", then left-click a destination. Your soldiers patrol there and back.",
        ],
        detail: "Aggressive soldiers chase enemies. Defensive soldiers return after a short \
                 chase. Hold ground prevents pursuit.",
        scene: Scene::Lantern,
        icon: Icon::Unit(UnitType::Archer, 2),
    },
    Tip {
        title: "Formations",
        lead: [
            "Hold the ",
            "right mouse button",
            " where the line should form, then drag in the direction your army should face.",
        ],
        detail: "Infantry lead, followed by archers. Cavalry and siege units take the rear.",
        scene: Scene::Rome,
        icon: Icon::Unit(UnitType::Cavalry, 1),
    },
    Tip {
        title: "Attrition",
        lead: [
            "Between fights, your wounded units ",
            "heal slowly",
            " inside your borders while most enemy units there lose health.",
        ],
        detail: "Fall back behind your borders to recover. Scouts are immune to attrition.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::Castle),
    },
    Tip {
        title: "Capturing cities",
        lead: [
            "Land the final blow on a ",
            "town center",
            " to capture the city and its buildings.",
        ],
        detail: "In a Capital match, retake a lost capital before your rival finishes \
                 assimilating it.",
        scene: Scene::Rome,
        icon: Icon::Building(BuildingType::TownCenter),
    },
    Tip {
        title: "Raiding",
        lead: [
            "Destroy a rival’s completed building to loot ",
            "one fifth",
            " of its cost. You can only keep what fits in your stores.",
        ],
        detail: "Outlying farms and mines make good raid targets.",
        scene: Scene::Thebes,
        icon: Icon::Unit(UnitType::Cavalry, 1),
    },
    Tip {
        title: "Building walls",
        lead: [
            "From the Classical Age, choose ",
            "Wall",
            " under Military and click two points on your border. Roads get gates automatically.",
        ],
        detail: "Buy arrow slits at any completed gate to upgrade all your gates, including \
                 future ones.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::Wall),
    },
    Tip {
        title: "Castles",
        lead: [
            "Select soldiers and ",
            "right-click a friendly castle",
            " to garrison them. Each soldier adds an arrow to its volley, up to ten in all.",
        ],
        detail: "If the castle falls, the soldiers get out alive.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::Castle),
    },
    Tip {
        title: "Siege engines",
        lead: [
            "Keep ",
            "siege engines",
            " behind your army. They can destroy buildings from a distance.",
        ],
        detail: "Infantry and cavalry can quickly take them down if they get close.",
        scene: Scene::Rome,
        icon: Icon::Unit(UnitType::Catapult, 1),
    },
    Tip {
        title: "Crossing water",
        lead: [
            "Build a ",
            "dockyard",
            " and your land units will row across water automatically.",
        ],
        detail: "Only ships can fight at sea. Land units must reach shore before they can attack.",
        scene: Scene::Harbor,
        icon: Icon::Building(BuildingType::Dockyard),
    },
    Tip {
        title: "World wonders",
        lead: [
            "Only the ",
            "first player",
            " to finish a wonder gets to keep it. Rivals lose their foundations for that wonder.",
        ],
        detail: "A completed wonder can’t be attacked. Its bonus lasts as long as you hold it.",
        scene: Scene::Thebes,
        icon: Icon::Building(BuildingType::GreatPyramid),
    },
    Tip {
        title: "Rally points",
        lead: [
            "Select your barracks and ",
            "right-click the map",
            " to set a destination for new soldiers.",
        ],
        detail: "To put new citizens straight to work, select your town center and right-click a \
                 workplace.",
        scene: Scene::Harbor,
        icon: Icon::Building(BuildingType::Barracks),
    },
    Tip {
        title: "Control groups",
        lead: [
            "Press ",
            "Ctrl + a number",
            " to save your selection. Press the number once to select that group or twice to \
             center the camera on it.",
        ],
        detail: "Hold Shift and press the number to add the group to your current selection.",
        scene: Scene::Rome,
        icon: Icon::Unit(UnitType::Cavalry, 2),
    },
    Tip {
        title: "Population",
        lead: [
            "Every unit uses population space. At the cap, select units you can spare and press ",
            "{delete}",
            " to free up room.",
        ],
        detail: "Scholars outside a university can work as citizens until you call them back.",
        scene: Scene::Terrace,
        icon: Icon::Unit(UnitType::Scholar, 1),
    },
    Tip {
        title: "Winning by land",
        lead: [
            "In a Territory match, hold ",
            "60% of the settled land",
            " with 4 cities for 3 minutes. Everyone sees the countdown.",
        ],
        detail: "To stop a rival’s countdown, take one of their cities or settle more land \
                 yourself.",
        scene: Scene::Lantern,
        icon: Icon::Building(BuildingType::TownCenter),
    },
    Tip {
        title: "The wrong place",
        lead: [
            "Select a building that isn’t finished and press ",
            "{delete}",
            " to take it back.",
        ],
        detail:
            "You get back what hasn’t been built yet. A piece of wall can go alone or with the \
                 rest of its wall.",
        scene: Scene::Thebes,
        icon: Icon::Building(BuildingType::Barracks),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_unit_icon_names_an_existing_tier() {
        let units = sim::GameData::embedded().unit_defs;
        for tip in TIPS {
            if let Icon::Unit(unit, tier) = tip.icon {
                assert!(
                    (1..=units.tiers(unit)).contains(&tier),
                    "{} uses {unit:?} tier {tier}",
                    tip.title
                );
            }
        }
    }

    #[test]
    fn the_tip_on_winning_by_land_has_the_rules_numbers() {
        use shared::{TERRITORY_CITIES, TERRITORY_HOLD_SECONDS, TERRITORY_WIN_PERMILLE};
        let tip = TIPS.iter().find(|tip| tip.title == "Winning by land");
        let lead = tip.expect("the tip").lead.concat();
        for number in [
            format!("{}% of the settled land", TERRITORY_WIN_PERMILLE / 10),
            format!("{TERRITORY_CITIES} cities"),
            format!("{} minutes", TERRITORY_HOLD_SECONDS / 60),
        ] {
            assert!(lead.contains(&number), "{number}");
        }
    }

    #[test]
    fn each_tip_has_a_highlight_and_two_plain_paragraphs() {
        for tip in TIPS {
            assert!(!tip.lead[1].trim().is_empty(), "{}", tip.title);
            let lead = tip.lead.concat();
            for text in [tip.title, lead.as_str(), tip.detail] {
                assert!(!text.is_empty(), "{}", tip.title);
                let shown = crate::keys::Keys::default().fill(text).into_owned();
                assert!(!shown.contains('{'), "{shown}");
                assert_eq!(text.trim(), text, "{}", tip.title);
                assert!(!text.contains("  ") && !text.contains('*'), "{text}");
            }
        }
    }
}
