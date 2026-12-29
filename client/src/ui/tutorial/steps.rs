//! What the tutorial teaches: its parts, and the steps of each in order.
//!
//! Usage reports and the server's dashboard know a step by its number
//! (`TUTORIAL_STEPS` in `server/src/stats_api.rs`), so a new step goes after
//! the others.

use std::ops::Range;

use shared::{BuildingType, UnitType};

/// What a step asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// At least one of the player's citizens selected.
    SelectCitizens,
    /// A building of the type laid down (begun is enough).
    Placed(BuildingType),
    /// This many of the player's citizens.
    Citizens(u32),
    /// This many of the player's soldiers.
    Soldiers(u32),
    /// One of the rival's units or buildings brought down.
    RivalFalls,
    /// The first age's level of every one of [`TRACKS`], and of as many of
    /// the Library's tracks as the next age asks for, ordered or done.
    Research,
    /// This many of the player's scholars.
    Scholars(u32),
    /// A scout exploring by itself.
    Exploring,
    /// The player in this age, counted from 1.
    Age(u32),
    /// This many of the player's cities, begun or finished.
    Cities(u32),
    /// Some gold in the player's stores: there is none to begin with.
    Gold,
    /// A rare resource held: a merchant of the player's camps at its site.
    Rare,
    /// A trade road between two of the player's cities: their caravan has
    /// walked from one to the other.
    TradeRoad,
    /// A rally point set at a building that trains soldiers.
    Rally,
    /// At least this many of each of these soldiers.
    Army(&'static [(UnitType, u32)]),
    /// This many of the player's soldiers on their way to the rival's
    /// capital.
    March(u32),
    /// The rival's capital in the player's hands.
    CapitalTaken,
    /// The match won.
    Victory,
}

/// The Library's tracks later steps count on: Civic allows the second city,
/// Military unlocks the stable and Science the university.
pub const TRACKS: [&str; 3] = ["civic", "military", "science"];

/// The army that takes the rival's capital, however it is led there. A
/// soldier on a rival's land loses a health point a second, so one of twelve
/// is worn down before the city falls unless it is led well. And no more to
/// order at the barracks than its queue holds.
pub const ARMY: &[(UnitType, u32)] = &[
    (UnitType::Infantry, 8),
    (UnitType::Archer, 4),
    (UnitType::Cavalry, 4),
];

/// How many of them must be on the march: half of them wouldn't do, and one
/// or two left behind don't matter.
pub const MARCHED: u32 = 14;

/// One step of the tutorial.
pub struct Step {
    pub title: &'static str,
    /// The middle span highlights the action or target. Here and in `text`
    /// a key is named by what it does, `{attack_move}` (`Keys::fill`).
    pub instruction: [&'static str; 3],
    /// Why it matters or where to look. `{rival}` is replaced by the way to
    /// the rival's town and `{site}` by the way to what the step looks for
    /// (ground for a second city, a rare resource), as directions on the
    /// screen.
    pub text: &'static str,
    pub goal: Goal,
}

/// The steps, in order.
pub const STEPS: &[Step] = &[
    Step {
        title: "Select your citizens",
        instruction: ["Left-click ", "one citizen", " beside your Small City."],
        text: "The gold arrow points to an idle citizen. Hold the left mouse button and drag a box to select several.",
        goal: Goal::SelectCitizens,
    },
    Step {
        title: "Build a farm",
        instruction: ["Choose ", "Farm under Civilian", ". Click open ground inside the dashed city circle."],
        text: "The gold diamond suggests a spot. Any green preview works. Citizens farm here for food.",
        goal: Goal::Placed(BuildingType::Farm),
    },
    Step {
        title: "Cut wood",
        instruction: ["Select a citizen and choose ", "Lumber Camp", ". Click open ground by the trees below your city."],
        text: "Try the gold diamond. Each green tree supports one woodcutter. Red trees are already claimed.",
        goal: Goal::Placed(BuildingType::LumberCamp),
    },
    Step {
        title: "Quarry stone",
        instruction: ["Select a citizen and choose ", "Mine", ". Click open ground near the peaks above your city."],
        text: "Try the gold diamond or any spot inside your border within 7 tiles of a green peak. Red peaks are claimed.",
        goal: Goal::Placed(BuildingType::Mine),
    },
    Step {
        title: "Train citizens",
        instruction: ["Select your Small City and train citizens until you have ", "six in total", "."],
        text: "New citizens find work on their own. To assign one, select them and right-click a workplace.",
        goal: Goal::Citizens(6),
    },
    Step {
        title: "Build a barracks",
        instruction: ["Select a citizen, choose ", "Barracks under Military", " and place it in town."],
        text: "When construction finishes, you can train soldiers there.",
        goal: Goal::Placed(BuildingType::Barracks),
    },
    Step {
        title: "Raise an army",
        instruction: ["Select the barracks and train ", "three soldiers", "."],
        text: "Hoplites hold the line while slingers attack from behind them.",
        goal: Goal::Soldiers(3),
    },
    Step {
        title: "Attack",
        instruction: ["Select your soldiers, press ", "{attack_move}", " and click toward the rival town."],
        text: "Head {rival} and bring down one enemy unit or building. Your soldiers attack as they march.",
        goal: Goal::RivalFalls,
    },
    // An empire.
    Step {
        title: "Build a library",
        instruction: ["Select a citizen, choose ", "Library under Civilian", " and place it in town."],
        text: "Its research improves your whole empire for the rest of the match, and leads to the next age.",
        goal: Goal::Placed(BuildingType::Library),
    },
    Step {
        title: "Start your research",
        instruction: ["Select the library and click ", "Military, Civic and Science", "."],
        text: "Civic allows a second city, Military unlocks the stable and Science the university. Any three of the four tracks open the next age.",
        goal: Goal::Research,
    },
    Step {
        title: "Send out a scout",
        instruction: ["Train a ", "Pathfinder", " at the barracks, select it and press {explore}."],
        text: "It explores on its own while your library works. Knowing the land and where your rival lives pays off later.",
        goal: Goal::Exploring,
    },
    Step {
        title: "Enter a new age",
        instruction: ["When all three are done, select the library and click ", "Next age", "."],
        text: "There are eight ages. Each new one raises your population cap and storage and opens new buildings, such as the market and temple now.",
        goal: Goal::Age(2),
    },
    Step {
        title: "Found a second city",
        instruction: ["Select three citizens, choose ", "Small City under Civilian", " and place it near your border."],
        text: "Look {site} for open ground. A city claims land of its own, and trade earns more the farther apart your cities are.",
        goal: Goal::Cities(2),
    },
    Step {
        title: "Build a university",
        instruction: ["Choose ", "University under Civilian", " and place it inside either city's dashed circle."],
        text: "From the third age on, every advance costs knowledge, which scholars in a university bring in.",
        goal: Goal::Placed(BuildingType::University),
    },
    Step {
        title: "Train scholars",
        instruction: ["Select the university and train ", "two scholars", "."],
        text: "They work inside and stay there, for twelve knowledge a minute each. A university has room for six.",
        goal: Goal::Scholars(2),
    },
    Step {
        title: "Build a market",
        instruction: ["Place a ", "market", " in your first city, on the side facing away from the second."],
        text: "It buys and sells resources for gold, and trains the caravans that trade between your cities.",
        goal: Goal::Placed(BuildingType::Market),
    },
    Step {
        title: "Sell at the market",
        instruction: ["Select the market and click ", "Sell in the Wood row", "."],
        text: "That turns a hundred wood into gold, which later ages, ships and merchants cost. Each sale lowers the price for a while.",
        goal: Goal::Gold,
    },
    Step {
        title: "Work a rare resource",
        instruction: ["Train a ", "merchant", " at the market, select it and right-click the rare resource near your town."],
        text: "Look {site} of your Small City. While a merchant camps there it brings some in, with a bonus for your whole empire.",
        goal: Goal::Rare,
    },
    Step {
        title: "Open a trade route",
        instruction: ["Select the market and train a ", "caravan", ". It leaves for your other city by itself."],
        text: "It is paid in gold at each end for as long as both cities stand, and a longer route pays more.",
        goal: Goal::TradeRoad,
    },
    // Conquest.
    Step {
        title: "Build a stable",
        instruction: ["Select a citizen, choose ", "Stable under Military", " and place it in town."],
        text: "It trains horsemen, your fastest soldiers. They do extra damage to archers, siege engines and citizens.",
        goal: Goal::Placed(BuildingType::Stable),
    },
    Step {
        title: "Set a rally point",
        instruction: ["Select the barracks and ", "right-click open ground", " outside your town."],
        text: "Soldiers trained there walk to it by themselves. Pick a spot to the {rival}, toward your rival, and do the same at the stable.",
        goal: Goal::Rally,
    },
    Step {
        title: "Raise a mixed army",
        instruction: ["Train until you have ", "eight hoplites, four slingers and four horsemen", "."],
        text: "Hoplites do extra damage to horsemen and to buildings. Slingers strike from a distance, behind them. Horsemen get there first.",
        goal: Goal::Army(ARMY),
    },
    Step {
        title: "March on your rival",
        instruction: ["Select the whole army, press ", "{attack_move}", " and click just short of the rival's border."],
        text: "Head {rival} and let them gather there. Soldiers slowly lose health on a rival's land, so they should go in together.",
        goal: Goal::March(MARCHED),
    },
    Step {
        title: "Guard your home",
        instruction: ["While the army is away, build a ", "temple", " inside your first city's dashed circle."],
        text: "As long as it stands, that city shoots at any enemy in reach. Rivals in other matches do attack, so never leave home open.",
        goal: Goal::Placed(BuildingType::Temple),
    },
    Step {
        title: "Take the capital",
        instruction: ["Once they have gathered, select them all and ", "right-click the rival's city", "."],
        text: "A city isn't razed. When its health is gone it changes hands, with everything around it. Hoplites hit buildings hardest, until you have siege engines.",
        goal: Goal::CapitalTaken,
    },
    Step {
        title: "Hold the city",
        instruction: ["Keep your soldiers there for ", "one minute", " while the city settles."],
        text: "Until then a rival can take it back. Whoever loses their capital for good is out, and the last empire standing wins.",
        goal: Goal::Victory,
    },
];

/// A part of the tutorial: a player can stop after any, and start from any.
pub struct Part {
    /// How `Settings::tutorial_done` knows it. Never change one that has
    /// shipped.
    pub key: &'static str,
    pub name: &'static str,
    /// What it teaches, on the main menu's list of the parts.
    pub about: &'static str,
    /// About how long it takes someone who reads every card.
    pub minutes: u32,
    /// Its steps, as indices into [`STEPS`].
    pub steps: Range<usize>,
}

pub const PARTS: [Part; 3] = [
    Part {
        key: "basics",
        name: "The basics",
        about: "Gather resources, build a town and win a first fight.",
        minutes: 5,
        steps: 0..8,
    },
    Part {
        key: "empire",
        name: "An empire",
        about: "Research, a new age, a second city, scholars and trade.",
        minutes: 5,
        steps: 8..19,
    },
    Part {
        key: "conquest",
        name: "Conquest",
        about: "A mixed army, and your rival's capital.",
        minutes: 5,
        steps: 19..26,
    },
];
