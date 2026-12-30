//! The keys the player can change (Settings, Keys), and what is printed on
//! them.
//!
//! A key is a place on the keyboard (`KeyCode`, called after what a US one
//! has there), so the keys that move the camera lie together on every
//! keyboard. What is printed there differs: a French keyboard has Q where a
//! US one has A. A player must read the name of the key they are to press,
//! so everything that names a key asks [`Keys::name`] (or [`Keys::fill`],
//! for a text). Bevy says what is printed on a key only when it is pressed,
//! so [`learn`] goes by the presses, and takes the rest from the layouts it
//! knows as soon as one key gives them away.
//!
//! Some keys mean the same whatever the player sets ([`fixed`]): Esc, the
//! arrows, Shift, Ctrl and ⌘, and the numbers of the control groups.

use std::borrow::Cow;
use std::collections::BTreeMap;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use shared::UnitType;

use crate::settings::Settings;

/// Something a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    PanUp,
    PanDown,
    PanLeft,
    PanRight,
    AttackMove,
    Patrol,
    Stop,
    Explore,
    /// Orders for an airfield's squadrons.
    Raid,
    Cover,
    Delete,
    /// Held: the lines from the selected units to where they are going.
    ShowOrders,
    Train(UnitType),
    Goals,
    Chat,
    Console,
    Debug,
}

/// The actions besides training, in the order the settings list them.
const PLAIN: [Action; 16] = [
    Action::PanUp,
    Action::PanDown,
    Action::PanLeft,
    Action::PanRight,
    Action::AttackMove,
    Action::Patrol,
    Action::Stop,
    Action::Explore,
    Action::Raid,
    Action::Cover,
    Action::Delete,
    Action::ShowOrders,
    Action::Goals,
    Action::Chat,
    Action::Console,
    Action::Debug,
];

/// Where the settings list an action, and when its key does something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Camera,
    /// With units selected.
    Units,
    /// With a building selected that trains the unit.
    Training,
    Interface,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Camera, Part::Units, Part::Training, Part::Interface];
}

impl Action {
    /// Every action there is. A new type of unit is among them by itself.
    pub fn all() -> impl Iterator<Item = Action> {
        PLAIN
            .into_iter()
            .chain(UnitType::ALL.into_iter().map(Action::Train))
    }

    pub fn part(self) -> Part {
        match self {
            Action::PanUp | Action::PanDown | Action::PanLeft | Action::PanRight => Part::Camera,
            Action::AttackMove
            | Action::Patrol
            | Action::Stop
            | Action::Explore
            | Action::Raid
            | Action::Cover
            | Action::Delete
            | Action::ShowOrders => Part::Units,
            Action::Train(_) => Part::Training,
            Action::Goals | Action::Chat | Action::Console | Action::Debug => Part::Interface,
        }
    }

    /// How the settings file and [`Keys::fill`] call it. Never change one
    /// that has shipped.
    fn id(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Action::PanUp => "pan_up",
            Action::PanDown => "pan_down",
            Action::PanLeft => "pan_left",
            Action::PanRight => "pan_right",
            Action::AttackMove => "attack_move",
            Action::Patrol => "patrol",
            Action::Stop => "stop",
            Action::Explore => "explore",
            Action::Raid => "raid",
            Action::Cover => "cover",
            Action::Delete => "delete",
            Action::ShowOrders => "show_orders",
            Action::Goals => "goals",
            Action::Chat => "chat",
            Action::Console => "console",
            Action::Debug => "debug",
            Action::Train(unit) => return Cow::Owned(format!("train_{unit:?}")),
        })
    }

    /// The keys it starts with: for some either of two, for some none.
    fn usual(self) -> [Option<KeyCode>; 2] {
        let one = |key| [Some(key), None];
        match self {
            Action::PanUp => one(KeyCode::KeyW),
            Action::PanDown => one(KeyCode::KeyS),
            Action::PanLeft => one(KeyCode::KeyA),
            Action::PanRight => one(KeyCode::KeyD),
            Action::AttackMove => one(KeyCode::KeyA),
            Action::Patrol => one(KeyCode::KeyP),
            Action::Stop => one(KeyCode::KeyS),
            Action::Explore => one(KeyCode::KeyE),
            Action::Raid => one(KeyCode::KeyR),
            Action::Cover => one(KeyCode::KeyC),
            // Backspace is what a Mac keyboard's delete key sends.
            Action::Delete => [Some(KeyCode::Delete), Some(KeyCode::Backspace)],
            Action::ShowOrders => [Some(KeyCode::AltLeft), Some(KeyCode::AltRight)],
            Action::Goals => one(KeyCode::KeyG),
            Action::Chat => [Some(KeyCode::Enter), Some(KeyCode::NumpadEnter)],
            Action::Console => one(KeyCode::Backquote),
            Action::Debug => one(KeyCode::F3),
            Action::Train(unit) => match unit {
                UnitType::Citizen => one(KeyCode::KeyC),
                UnitType::FishingBoat => one(KeyCode::KeyF),
                UnitType::Scholar => one(KeyCode::KeyR),
                UnitType::Infantry => one(KeyCode::KeyI),
                UnitType::Archer => one(KeyCode::KeyH),
                UnitType::Cavalry => one(KeyCode::KeyV),
                UnitType::MountedArcher => one(KeyCode::KeyM),
                UnitType::Caravan => one(KeyCode::KeyT),
                UnitType::Merchant => one(KeyCode::KeyN),
                UnitType::Squadron => one(KeyCode::KeyQ),
                UnitType::Warship
                | UnitType::HeavyWarship
                | UnitType::Scout
                | UnitType::Catapult
                | UnitType::Trebuchet => [None; 2],
            },
        }
    }

    /// Whether one press could mean both this and `other`. Units and a
    /// building are never selected together, nor two kinds of building, and
    /// the chat is only there in matches that have no console.
    fn meets(self, other: Action) -> bool {
        match (self, other) {
            (Action::Chat, Action::Console) | (Action::Console, Action::Chat) => false,
            (Action::Train(a), Action::Train(b)) => trained_together(a, b),
            // An airfield trains squadrons and gives them their orders.
            (Action::Raid | Action::Cover | Action::Stop, Action::Train(UnitType::Squadron))
            | (Action::Train(UnitType::Squadron), Action::Raid | Action::Cover | Action::Stop) => {
                true
            }
            _ => !matches!(
                (self.part(), other.part()),
                (Part::Units, Part::Training) | (Part::Training, Part::Units)
            ),
        }
    }
}

/// Whether some building trains both.
fn trained_together(a: UnitType, b: UnitType) -> bool {
    static TOGETHER: std::sync::OnceLock<Vec<Vec<UnitType>>> = std::sync::OnceLock::new();
    TOGETHER
        .get_or_init(|| {
            let data = sim::GameData::embedded();
            let defs = shared::BuildingType::ALL.iter();
            defs.filter_map(|&kind| data.building_defs.for_type(kind))
                .map(|def| def.trains.clone())
                .collect()
        })
        .iter()
        .any(|trains| trains.contains(&a) && trains.contains(&b))
}

/// The keys an action can have besides the letters: how the settings file
/// calls each, what a US keyboard prints on it, and the same for a small
/// key cap if that is too long.
const OTHERS: &[(KeyCode, &str, &str, &str)] = &[
    // The game has always called it that.
    (KeyCode::Backquote, "Backquote", "~", ""),
    (KeyCode::Minus, "Minus", "-", ""),
    (KeyCode::Equal, "Equal", "=", ""),
    (KeyCode::BracketLeft, "BracketLeft", "[", ""),
    (KeyCode::BracketRight, "BracketRight", "]", ""),
    (KeyCode::Backslash, "Backslash", "\\", ""),
    (KeyCode::Semicolon, "Semicolon", ";", ""),
    (KeyCode::Quote, "Quote", "'", ""),
    (KeyCode::Comma, "Comma", ",", ""),
    (KeyCode::Period, "Period", ".", ""),
    (KeyCode::Slash, "Slash", "/", ""),
    (KeyCode::IntlBackslash, "IntlBackslash", "<", ""),
    (KeyCode::Space, "Space", "Space", ""),
    (KeyCode::Tab, "Tab", "Tab", ""),
    (KeyCode::Enter, "Enter", "Enter", ""),
    (KeyCode::Backspace, "Backspace", "Backspace", "Bksp"),
    (KeyCode::Delete, "Delete", "Delete", "Del"),
    (KeyCode::Insert, "Insert", "Insert", "Ins"),
    (KeyCode::Home, "Home", "Home", ""),
    (KeyCode::End, "End", "End", ""),
    (KeyCode::PageUp, "PageUp", "Page Up", "PgUp"),
    (KeyCode::PageDown, "PageDown", "Page Down", "PgDn"),
    (KeyCode::AltLeft, "AltLeft", "Alt", ""),
    (KeyCode::AltRight, "AltRight", "Right Alt", "RAlt"),
    (KeyCode::NumpadAdd, "NumpadAdd", "Num +", "N+"),
    (KeyCode::NumpadSubtract, "NumpadSubtract", "Num -", "N-"),
    (KeyCode::NumpadMultiply, "NumpadMultiply", "Num *", "N*"),
    (KeyCode::NumpadDivide, "NumpadDivide", "Num /", "N/"),
    (KeyCode::NumpadDecimal, "NumpadDecimal", "Num .", "N."),
    (KeyCode::NumpadEnter, "NumpadEnter", "Num Enter", "NEnt"),
    (KeyCode::F1, "F1", "F1", ""),
    (KeyCode::F2, "F2", "F2", ""),
    (KeyCode::F3, "F3", "F3", ""),
    (KeyCode::F4, "F4", "F4", ""),
    (KeyCode::F5, "F5", "F5", ""),
    (KeyCode::F6, "F6", "F6", ""),
    (KeyCode::F7, "F7", "F7", ""),
    (KeyCode::F8, "F8", "F8", ""),
    (KeyCode::F9, "F9", "F9", ""),
    (KeyCode::F10, "F10", "F10", ""),
    // The browser page uses F11 even if an old settings file assigned it.
    #[cfg(not(target_arch = "wasm32"))]
    (KeyCode::F11, "F11", "F11", ""),
    (KeyCode::F12, "F12", "F12", ""),
];

const LETTERS: [(KeyCode, &str); 26] = [
    (KeyCode::KeyA, "KeyA"),
    (KeyCode::KeyB, "KeyB"),
    (KeyCode::KeyC, "KeyC"),
    (KeyCode::KeyD, "KeyD"),
    (KeyCode::KeyE, "KeyE"),
    (KeyCode::KeyF, "KeyF"),
    (KeyCode::KeyG, "KeyG"),
    (KeyCode::KeyH, "KeyH"),
    (KeyCode::KeyI, "KeyI"),
    (KeyCode::KeyJ, "KeyJ"),
    (KeyCode::KeyK, "KeyK"),
    (KeyCode::KeyL, "KeyL"),
    (KeyCode::KeyM, "KeyM"),
    (KeyCode::KeyN, "KeyN"),
    (KeyCode::KeyO, "KeyO"),
    (KeyCode::KeyP, "KeyP"),
    (KeyCode::KeyQ, "KeyQ"),
    (KeyCode::KeyR, "KeyR"),
    (KeyCode::KeyS, "KeyS"),
    (KeyCode::KeyT, "KeyT"),
    (KeyCode::KeyU, "KeyU"),
    (KeyCode::KeyV, "KeyV"),
    (KeyCode::KeyW, "KeyW"),
    (KeyCode::KeyX, "KeyX"),
    (KeyCode::KeyY, "KeyY"),
    (KeyCode::KeyZ, "KeyZ"),
];

/// What keyboards other than the US one print on their keys, as far as
/// everyone's of that kind agree: the French and Belgian one, and the
/// German one and its neighbours.
const LAYOUTS: [&[(KeyCode, &str)]; 2] = [
    &[
        (KeyCode::KeyQ, "A"),
        (KeyCode::KeyA, "Q"),
        (KeyCode::KeyW, "Z"),
        (KeyCode::KeyZ, "W"),
        (KeyCode::Semicolon, "M"),
        (KeyCode::KeyM, ","),
        (KeyCode::Comma, ";"),
        (KeyCode::Period, ":"),
    ],
    &[(KeyCode::KeyY, "Z"), (KeyCode::KeyZ, "Y")],
];

/// How the settings file calls `key`, if an action can have it.
fn id_of(key: KeyCode) -> Option<&'static str> {
    let letters = LETTERS.iter().copied();
    let others = OTHERS.iter().map(|&(key, id, ..)| (key, id));
    letters
        .chain(others)
        .find_map(|(other, id)| (other == key).then_some(id))
}

fn from_id(id: &str) -> Option<KeyCode> {
    let letters = LETTERS.iter().copied();
    let others = OTHERS.iter().map(|&(key, id, ..)| (key, id));
    letters
        .chain(others)
        .find_map(|(key, other)| (other == id).then_some(key))
}

/// What a US keyboard prints on `key`.
fn us_print(key: KeyCode) -> &'static str {
    let letter = LETTERS.iter().find(|(other, _)| *other == key);
    let other = || OTHERS.iter().find(|(other, ..)| *other == key);
    letter
        .map(|(_, id)| &id[3..])
        .or_else(|| other().map(|(_, _, print, _)| *print))
        .unwrap_or_default()
}

/// Why no action can have `key`, for one the game keeps to itself.
fn fixed(key: KeyCode) -> &'static str {
    use KeyCode::*;
    match key {
        #[cfg(target_arch = "wasm32")]
        F11 => "F11 toggles full screen in the browser",
        ShiftLeft | ShiftRight | ControlLeft | ControlRight | SuperLeft | SuperRight => {
            "Shift, Ctrl and Command go with other keys"
        }
        ArrowUp | ArrowDown | ArrowLeft | ArrowRight => "The arrows always move the camera",
        Digit0 | Digit1 | Digit2 | Digit3 | Digit4 | Digit5 | Digit6 | Digit7 | Digit8 | Digit9
        | Numpad0 | Numpad1 | Numpad2 | Numpad3 | Numpad4 | Numpad5 | Numpad6 | Numpad7
        | Numpad8 | Numpad9 => "The numbers are for control groups",
        _ => "The game can't use that key",
    }
}

/// The player's keys, and what is printed on them.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct Keys {
    /// Only what differs from the game's own.
    changed: BTreeMap<Action, KeyCode>,
    /// What this keyboard prints on a key, where a US one has something
    /// else. Found out ([`learn`]), not chosen.
    printed: BTreeMap<KeyCode, String>,
}

/// [`Keys`] in the settings file. What it can't make out is left out.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    changed: BTreeMap<String, String>,
    printed: BTreeMap<String, String>,
}

impl From<Saved> for Keys {
    fn from(saved: Saved) -> Self {
        let action = |id: &str| Action::all().find(|action| action.id() == id);
        let mut keys = Keys::default();
        for (id, key) in &saved.changed {
            if let (Some(action), Some(key)) = (action(id), from_id(key)) {
                keys.set(action, key);
            }
        }
        for (key, print) in saved.printed {
            if let Some(key) = from_id(&key).filter(|_| (1..=3).contains(&print.chars().count())) {
                keys.printed.insert(key, print);
            }
        }
        keys
    }
}

impl From<Keys> for Saved {
    fn from(keys: Keys) -> Self {
        let name = |key| id_of(key).unwrap_or_default().to_owned();
        Saved {
            changed: keys
                .changed
                .into_iter()
                .map(|(action, key)| (action.id().into_owned(), name(key)))
                .collect(),
            printed: keys
                .printed
                .into_iter()
                .map(|(key, print)| (name(key), print))
                .collect(),
        }
    }
}

impl Keys {
    /// The keys that do it: the one the player chose, or the game's own.
    fn of(&self, action: Action) -> impl Iterator<Item = KeyCode> + Clone {
        let keys = match self.changed.get(&action) {
            Some(&key) => [Some(key), None],
            None => action.usual(),
        };
        keys.into_iter().flatten()
    }

    pub fn just_pressed(&self, action: Action, keyboard: &ButtonInput<KeyCode>) -> bool {
        self.of(action).any(|key| keyboard.just_pressed(key))
    }

    pub fn pressed(&self, action: Action, keyboard: &ButtonInput<KeyCode>) -> bool {
        self.of(action).any(|key| keyboard.pressed(key))
    }

    /// What is printed on the key for `action`, for a text: "Delete". Empty
    /// if it has none.
    pub fn name(&self, action: Action) -> &str {
        self.of(action).next().map_or("", |key| self.print(key))
    }

    /// The same for a small key cap: "Del".
    pub fn cap(&self, action: Action) -> Option<String> {
        let key = self.of(action).next()?;
        let short = OTHERS
            .iter()
            .find_map(|&(other, _, _, short)| (other == key).then_some(short))
            .filter(|short| !short.is_empty());
        Some(short.unwrap_or(self.print(key)).to_owned())
    }

    fn print(&self, key: KeyCode) -> &str {
        self.printed.get(&key).map_or(us_print(key), String::as_str)
    }

    /// `text` with the player's own keys in it: `{attack_move}` is the key
    /// for an attack-move.
    pub fn fill<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let mut filled = Cow::Borrowed(text);
        if text.contains('{') {
            for action in PLAIN {
                let mark = format!("{{{}}}", action.id());
                if filled.contains(&mark) {
                    filled = Cow::Owned(filled.replace(&mark, self.name(action)));
                }
            }
        }
        filled
    }

    /// Whether the key for `action` is of use while something is typed: all
    /// but the function keys.
    pub fn types(&self, action: Action) -> bool {
        let function_key = |key| (KeyCode::F1..=KeyCode::F12).contains(&key);
        !self.of(action).all(function_key)
    }

    /// Whether the key for `action` is the game's own.
    pub fn is_usual(&self, action: Action) -> bool {
        !self.changed.contains_key(&action)
    }

    /// What is printed on the key the game gives `action`.
    pub fn usual_name(&self, action: Action) -> &str {
        action.usual()[0].map_or("no key", |key| self.print(key))
    }

    /// Whether every key is the game's own.
    pub fn all_usual(&self) -> bool {
        self.changed.is_empty()
    }

    /// Give `action` the key the player pressed, or say why it can't have it.
    pub fn choose(&mut self, action: Action, key: KeyCode) -> Result<(), &'static str> {
        if id_of(key).is_none() {
            return Err(fixed(key));
        }
        self.set(action, key);
        Ok(())
    }

    fn set(&mut self, action: Action, key: KeyCode) {
        if action.usual().contains(&Some(key)) {
            self.changed.remove(&action);
        } else {
            self.changed.insert(action, key);
        }
    }

    pub fn reset(&mut self, action: Action) {
        self.changed.remove(&action);
    }

    /// Every key back to the game's own. The keyboard is still the same.
    pub fn reset_all(&mut self) {
        self.changed.clear();
    }

    /// The actions a press for `action` could mean as well. An order on a
    /// key that moves the camera isn't among them ([`Self::pans`]).
    pub fn clashes(&self, action: Action) -> Vec<Action> {
        Action::all()
            .filter(|&other| other != action && action.meets(other))
            .filter(|&other| {
                let parts = (action.part(), other.part());
                !matches!(
                    parts,
                    (Part::Camera, Part::Units) | (Part::Units, Part::Camera)
                )
            })
            .filter(|&other| self.share(action, other))
            .collect()
    }

    /// Whether the key for an order also moves the camera while it is held,
    /// as A and S do: a tap is the order.
    pub fn pans(&self, action: Action) -> bool {
        PLAIN
            .into_iter()
            .any(|pan| pan.part() == Part::Camera && self.share(action, pan))
    }

    fn share(&self, a: Action, b: Action) -> bool {
        self.of(a).any(|key| self.of(b).any(|other| other == key))
    }

    /// Take note that `key` has `print` on it. Whether that is news.
    fn learn(&mut self, key: KeyCode, print: &str) -> bool {
        if id_of(key).is_none() || self.print(key) == print {
            return false;
        }
        // The same print on another key, or what a US keyboard has here:
        // it is another keyboard than so far.
        let elsewhere = self.printed.iter().any(|(_, other)| other == print);
        if elsewhere || us_print(key) == print {
            self.printed.clear();
        }
        let known = LAYOUTS
            .into_iter()
            .find(|layout| layout.contains(&(key, print)));
        let news = known.unwrap_or(&[]).iter().copied().chain([(key, print)]);
        for (key, print) in news {
            if us_print(key) != print {
                self.printed.insert(key, print.to_owned());
            }
        }
        true
    }
}

/// What a press shows to be printed on its key, if the game's font has it:
/// a player with a Greek or Cyrillic layout has the Latin letters too.
fn print_of(key: &Key) -> Option<String> {
    let mark = match key {
        Key::Character(text) => {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none())?
        }
        Key::Dead(mark) => (*mark)?,
        _ => return None,
    };
    let shown = matches!(mark, '!'..='~' | '\u{a1}'..='\u{17f}');
    // Capital letters, but no two for one ("SS" for the German sharp s).
    let mut capital = mark.to_uppercase();
    let print = capital
        .next()
        .filter(|_| capital.next().is_none())
        .unwrap_or(mark);
    shown.then(|| print.to_string())
}

/// Find out what is printed on the keys from those the player presses.
pub fn learn(
    mut presses: MessageReader<KeyboardInput>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<Settings>,
) {
    use KeyCode::*;
    // With one of these held a key gives something else than it says.
    let shifted = keyboard.any_pressed([
        ShiftLeft,
        ShiftRight,
        ControlLeft,
        ControlRight,
        AltLeft,
        AltRight,
        SuperLeft,
        SuperRight,
    ]);
    for press in presses.read() {
        if shifted || press.repeat || !press.state.is_pressed() {
            continue;
        }
        let Some(print) = print_of(&press.logical_key) else {
            continue;
        };
        // Settings that change are saved: only when this is news, and never
        // for a key no action can have (the numbers, pressed all the time).
        if id_of(press.key_code).is_some() && settings.keys.print(press.key_code) != print {
            settings.keys.learn(press.key_code, &print);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_name_of_its_own_and_starts_with_a_key_it_can_have() {
        let mut ids = std::collections::BTreeSet::new();
        for action in Action::all() {
            assert!(ids.insert(action.id()), "{action:?}");
            for key in action.usual().into_iter().flatten() {
                let id = id_of(key).unwrap_or_else(|| panic!("{action:?}: {key:?}"));
                assert_eq!(from_id(id), Some(key));
                // The names in the file are Bevy's own.
                assert_eq!(id, format!("{key:?}"));
                assert!(!us_print(key).is_empty(), "{key:?}");
            }
        }
        assert_eq!(ids.len(), PLAIN.len() + UnitType::ALL.len());
    }

    #[test]
    fn a_changed_key_replaces_the_old_ones() {
        let mut keys = Keys::default();
        let mut keyboard = ButtonInput::default();
        keyboard.press(KeyCode::Backspace);
        assert!(keys.just_pressed(Action::Delete, &keyboard));
        keys.choose(Action::Delete, KeyCode::KeyX).unwrap();
        assert!(!keys.pressed(Action::Delete, &keyboard));
        keyboard.press(KeyCode::KeyX);
        assert!(keys.just_pressed(Action::Delete, &keyboard));
        assert_eq!(keys.name(Action::Delete), "X");
        assert!(!keys.is_usual(Action::Delete));
        // Its own key again is no change.
        keys.choose(Action::Delete, KeyCode::Delete).unwrap();
        assert!(keys.all_usual());
        assert!(keys.pressed(Action::Delete, &keyboard));
        assert_eq!(keys.name(Action::Delete), "Delete");
        assert_eq!(keys.cap(Action::Delete).as_deref(), Some("Del"));
        // One that starts without a key can have one.
        let scout = Action::Train(UnitType::Scout);
        assert_eq!(keys.cap(scout), None);
        keys.choose(scout, KeyCode::KeyO).unwrap();
        assert_eq!(keys.cap(scout).as_deref(), Some("O"));
        keys.reset(scout);
        assert_eq!(keys, Keys::default());
    }

    #[test]
    fn keys_with_a_meaning_of_their_own_are_refused() {
        let mut keys = Keys::default();
        for key in [
            KeyCode::ShiftLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::Digit4,
            KeyCode::Numpad0,
            KeyCode::ArrowUp,
            KeyCode::Escape,
            KeyCode::CapsLock,
        ] {
            assert!(keys.choose(Action::Stop, key).is_err(), "{key:?}");
        }
        assert!(keys.all_usual());
    }

    #[test]
    fn a_clash_is_one_press_that_could_mean_two_things() {
        let infantry = Action::Train(UnitType::Infantry);
        let archer = Action::Train(UnitType::Archer);
        let citizen = Action::Train(UnitType::Citizen);
        let mut keys = Keys::default();
        for action in Action::all() {
            assert_eq!(keys.clashes(action), [], "{action:?}");
        }
        // A and S also move the camera, held down.
        assert!(keys.pans(Action::AttackMove) && keys.pans(Action::Stop));
        assert!(!keys.pans(Action::Patrol));

        keys.choose(Action::Patrol, KeyCode::KeyS).unwrap();
        assert_eq!(keys.clashes(Action::Patrol), [Action::Stop]);
        assert_eq!(keys.clashes(Action::Stop), [Action::Patrol]);
        // The barracks trains both, and a city one of its own.
        keys.choose(archer, KeyCode::KeyI).unwrap();
        keys.choose(citizen, KeyCode::KeyI).unwrap();
        assert_eq!(keys.clashes(infantry), [archer]);
        assert_eq!(keys.clashes(citizen), []);
        // Units and buildings are never selected together.
        keys.choose(Action::Explore, KeyCode::KeyI).unwrap();
        assert_eq!(keys.clashes(infantry), [archer]);
        // The camera and the panels are always there.
        keys.choose(infantry, KeyCode::KeyW).unwrap();
        assert_eq!(keys.clashes(infantry), [Action::PanUp]);
        keys.choose(infantry, KeyCode::KeyG).unwrap();
        assert_eq!(keys.clashes(Action::Goals), [infantry]);
        // The chat and the console are never in the same match.
        keys.choose(Action::Chat, KeyCode::Backquote).unwrap();
        assert_eq!(keys.clashes(Action::Chat), []);
    }

    #[test]
    fn the_settings_file_keeps_them_and_what_it_cannot_read_is_left_out() {
        let mut keys = Keys::default();
        keys.choose(Action::AttackMove, KeyCode::KeyQ).unwrap();
        let archer = Action::Train(UnitType::Archer);
        keys.choose(archer, KeyCode::F5).unwrap();
        keys.learn(KeyCode::KeyQ, "A");
        let text = ron::to_string(&keys).unwrap();
        assert_eq!(ron::from_str::<Keys>(&text).unwrap(), keys);
        assert!(text.contains(r#""attack_move":"KeyQ""#), "{text}");
        let odd = r#"(changed: {"attack_move": "KeyQ", "fly": "KeyB", "stop": "Digit1"},
            printed: {"KeyQ": "A", "KeyZ": "a whole sentence", "Moon": "B"}, later: 3)"#;
        let odd = ron::from_str::<Keys>(odd).unwrap();
        assert_eq!(odd.name(Action::AttackMove), "A");
        assert_eq!((odd.changed.len(), odd.printed.len()), (1, 1));
        assert_eq!(ron::from_str::<Keys>("()").unwrap(), Keys::default());
    }

    #[test]
    fn one_key_gives_a_known_layout_away() {
        let mut keys = Keys::default();
        // A French player presses the key that says A.
        assert!(keys.learn(KeyCode::KeyQ, "A"));
        for (action, name) in [
            (Action::PanUp, "Z"),
            (Action::PanLeft, "Q"),
            (Action::PanDown, "S"),
            (Action::PanRight, "D"),
            (Action::AttackMove, "Q"),
            (Action::Train(UnitType::MountedArcher), ","),
        ] {
            assert_eq!(keys.name(action), name, "{action:?}");
        }
        assert!(!keys.learn(KeyCode::KeyA, "Q"));
        // They plug in a German one, and then a US one.
        assert!(keys.learn(KeyCode::KeyY, "Z"));
        assert_eq!(keys.name(Action::PanUp), "W");
        assert_eq!(keys.name(Action::AttackMove), "A");
        assert!(keys.learn(KeyCode::Semicolon, "Ö"));
        assert_eq!(keys.print(KeyCode::KeyZ), "Y");
        assert!(keys.learn(KeyCode::KeyZ, "Z"));
        assert_eq!(keys, Keys::default());
        // A layout it doesn't know is learned key by key.
        keys.learn(KeyCode::KeyS, "O");
        keys.learn(KeyCode::KeyP, "L");
        assert_eq!(keys.name(Action::Stop), "O");
        assert_eq!(keys.name(Action::Patrol), "L");
        assert_eq!(keys.name(Action::AttackMove), "A");
        // The keyboard stays when the keys go back to the game's own.
        keys.choose(Action::Stop, KeyCode::KeyX).unwrap();
        keys.reset_all();
        assert_eq!(keys.name(Action::Stop), "O");
    }

    #[test]
    fn a_press_tells_what_is_printed_unless_the_game_cannot_show_it() {
        let typed = |text: &str| print_of(&Key::Character(text.into()));
        assert_eq!(typed("q").as_deref(), Some("Q"));
        assert_eq!(typed("é").as_deref(), Some("É"));
        assert_eq!(typed("ß").as_deref(), Some("ß"));
        assert_eq!(typed(";").as_deref(), Some(";"));
        assert_eq!(typed("ф"), None);
        assert_eq!(typed("ab"), None);
        assert_eq!(print_of(&Key::Dead(Some('^'))).as_deref(), Some("^"));
        assert_eq!(print_of(&Key::Dead(None)), None);
        assert_eq!(print_of(&Key::Enter), None);
    }

    #[test]
    fn a_number_key_leaves_the_settings_alone() {
        #[derive(Resource, Default)]
        struct Written(u32);
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Settings>()
            .init_resource::<Written>()
            .add_systems(
                Update,
                // Settings that change are written to the disk.
                (
                    learn,
                    |settings: Res<Settings>, mut written: ResMut<Written>| {
                        written.0 += u32::from(settings.is_changed());
                    },
                )
                    .chain(),
            );
        app.update();
        let mut press = |key_code, print: &str| {
            let before = app.world().resource::<Written>().0;
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Character(print.into()),
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            app.world().resource::<Written>().0 - before
        };
        // The control groups, on a US and a French keyboard.
        for (key, print) in [
            (KeyCode::Digit1, "1"),
            (KeyCode::Digit1, "&"),
            (KeyCode::Numpad1, "1"),
        ] {
            assert_eq!(press(key, print), 0, "{key:?} {print}");
        }
        assert_eq!(press(KeyCode::KeyA, "a"), 0);
        assert_eq!(press(KeyCode::KeyA, "q"), 1);
        assert_eq!(press(KeyCode::KeyA, "q"), 0);
    }

    #[test]
    fn a_text_names_the_players_own_keys() {
        let mut keys = Keys::default();
        assert_eq!(keys.fill("Press {attack_move}."), "Press A.");
        keys.choose(Action::AttackMove, KeyCode::PageUp).unwrap();
        assert_eq!(
            keys.fill("{attack_move} or {delete} in {rival}"),
            "Page Up or Delete in {rival}"
        );
        assert!(matches!(keys.fill("Nothing"), Cow::Borrowed("Nothing")));
    }
}
