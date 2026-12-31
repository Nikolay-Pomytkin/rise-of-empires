use super::*;

#[test]
fn the_game_plays_on_its_own_server_unless_told_another() {
    let mut screen = MultiplayerScreen::default();
    fill_from(&mut screen, &Settings::default());
    assert!(!screen.other_server, "no address to show");
    assert_eq!(server_address(&screen), DEFAULT_SERVER_URL);

    // One of the player's own is remembered, and shown again.
    let settings = Settings {
        server_url: "wss://play.example/ws".to_owned(),
        ..Settings::default()
    };
    let mut screen = MultiplayerScreen::default();
    fill_from(&mut screen, &settings);
    assert!(screen.other_server);
    assert_eq!(server_address(&screen), "wss://play.example/ws");

    // Switched back, the address typed is not what is used.
    screen.other_server = false;
    assert_eq!(server_address(&screen), DEFAULT_SERVER_URL);
}

#[test]
fn only_another_server_is_remembered() {
    assert_eq!(remembered(DEFAULT_SERVER_URL), "");
    assert_eq!(remembered(&format!(" {DEFAULT_SERVER_URL}/ ")), "");
    assert_eq!(
        remembered(" wss://play.example/ws "),
        "wss://play.example/ws"
    );
}

#[test]
fn a_lobby_is_summed_up_in_a_few_words() {
    assert_eq!(seats_caption(1, 0), "1 player");
    assert_eq!(seats_caption(2, 1), "2 players, 1 computer");
    assert_eq!(seats_caption(3, 4), "3 players, 4 computers");
}

use egui::{Event, Modifiers, Pos2};
use protocol::{LobbySummary, SeatChoice, SeatInfo};
use shared::PlayerId;

struct Screen {
    ctx: egui::Context,
    form: MultiplayerScreen,
    net: NetClient,
    data: EmpireData,
    size: egui::Vec2,
    labels: Vec<(String, Rect)>,
}

impl Screen {
    fn new() -> Self {
        Self {
            ctx: default(),
            form: default(),
            net: default(),
            data: sim::load_empire_data(),
            size: vec2(1280., 720.),
            labels: vec![],
        }
    }
    fn enter(&mut self, you: u8) {
        self.net.status = Status::Online;
        self.net.you = PlayerId(you);
        self.net.lobby = Some(LobbyInfo {
            code: LobbyCode("ABC23".into()),
            name: "Sunday".into(),
            public: true,
            host: PlayerId(1),
            in_match: false,
            seats: (1..=2)
                .map(|i| SeatInfo {
                    name: format!("Player {i}"),
                    player: PlayerId(i),
                    connected: true,
                    choice: SeatChoice {
                        colour: i - 1,
                        ..default()
                    },
                })
                .collect(),
            settings: LobbySettings {
                map: MapKind::TwinBays,
                ai_opponents: 1,
                ..default()
            },
        });
    }
    fn frame(&mut self, events: Vec<Event>) -> Option<Action> {
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..default()
        });
        let action = self
            .form
            .draw(&self.ctx, &self.net, &self.data, &Art::default(), true);
        let output = self.ctx.end_pass();
        self.labels.clear();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                if shape.clip_rect.contains(r.center()) {
                    self.labels.push((t.galley.text().to_owned(), r));
                }
            }
        }
        output.drop_without_applying_deltas();
        action
    }
    fn at(&mut self, label: &str) -> Pos2 {
        self.frame(vec![]);
        self.frame(vec![]);
        self.labels
            .iter()
            .find(|(word, _)| word == label)
            .unwrap_or_else(|| panic!("{label} missing: {:?}", self.labels))
            .1
            .center()
    }
    fn press(&mut self, pos: Pos2) -> Option<Action> {
        self.frame(vec![Event::PointerMoved(pos)]);
        let click = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![click(true)]);
        self.frame(vec![click(false)])
    }
    fn click(&mut self, label: &str) -> Option<Action> {
        let pos = self.at(label);
        self.press(pos)
    }
}

#[test]
fn type_a_name_and_switch_between_servers_without_connecting_early() {
    let mut v = Screen::new();
    #[cfg(not(target_arch = "wasm32"))]
    {
        v.net.preflight = crate::compatibility::Preflight::Ready(std::time::Instant::now());
    }
    assert!(v.click("Connect").is_none());
    v.click("Ada");
    v.frame(vec![Event::Text("Elena".into())]);
    assert_eq!(v.form.name, "Elena");
    assert!(matches!(v.click("Sign in"), Some(Action::SignIn)));
    v.click("Play on another server");
    assert!(v.click("Connect").is_none());
    v.click("wss://example.org/ws");
    v.frame(vec![Event::Text("wss://example.org/ws".into())]);
    assert!(matches!(v.click("Connect"), Some(Action::Connect)));
    v.net.status = Status::Connecting;
    assert!(v.click("Connecting…").is_none());
    v.click("Play on the game's own server");
    assert!(v.form.other_server);
    v.net.status = Status::Offline;
    v.net.notice = Some(crate::net::OUTDATED.into());
    v.click("Play on the game's own server");
    assert_eq!(server_address(&v.form), DEFAULT_SERVER_URL);
    assert!(matches!(v.click("Back"), Some(Action::Back)));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_picker_only_offers_an_update_for_a_newer_server() {
    use crate::compatibility::Preflight;
    use protocol::PROTOCOL_VERSION;
    let mut v = Screen::new();
    v.form.name = "Ada".to_owned();
    assert!(v.click("Checking…").is_none());
    assert!(matches!(v.click("Back"), Some(Action::Back)));
    for status in [
        Preflight::Unreachable,
        Preflight::refused(DEFAULT_SERVER_URL, Some(PROTOCOL_VERSION - 1)),
        Preflight::refused(DEFAULT_SERVER_URL, None),
    ] {
        v.net.preflight = status;
        assert!(matches!(v.click("Retry"), Some(Action::Retry)));
        assert!(!v
            .labels
            .iter()
            .any(|(text, _)| text == "Update" || text == "Connect"));
    }
    let required = PROTOCOL_VERSION + 1;
    v.net.preflight = Preflight::refused(DEFAULT_SERVER_URL, Some(required));
    for size in [vec2(1280., 720.), vec2(640., 480.) / 1.5] {
        v.size = size;
        assert!(matches!(v.click("Update"), Some(Action::Update(v)) if v == required));
        assert!(matches!(v.click("Retry"), Some(Action::Retry)));
        assert!(matches!(v.click("Back"), Some(Action::Back)));
    }
    v.size = vec2(1280., 720.);
    v.form.server = "wss://play.example/ws".to_owned();
    v.click("Play on another server");
    assert!(matches!(v.click("Connect"), Some(Action::Connect)));
    assert!(!v.labels.iter().any(|(text, _)| text == "Update"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_server_notice_cannot_impersonate_a_protocol_refusal() {
    let mut v = Screen::new();
    v.form.name = "Ada".to_owned();
    v.form.other_server = true;
    v.form.server = "wss://play.example/ws".to_owned();
    v.net.notice = Some(crate::net::OUTDATED.to_owned());
    assert!(matches!(v.click("Connect"), Some(Action::Connect)));
    assert!(!v.labels.iter().any(|(text, _)| text == "Update"));
}

#[test]
fn esc_goes_back_but_never_leaves_a_lobby() {
    let esc = || {
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    let mut v = Screen::new();
    assert!(matches!(v.frame(esc()), Some(Action::Back)));
    v.net.status = Status::Online;
    assert!(matches!(v.frame(esc()), Some(Action::Back)));
    v.enter(1);
    assert!(v.frame(esc()).is_none());
    assert!(v.net.lobby.is_some());
}

#[test]
fn browse_refresh_join_by_code_or_list_and_create() {
    let mut v = Screen::new();
    v.net.status = Status::Online;
    v.at("No public lobbies");
    assert!(matches!(v.click("Refresh"), Some(Action::Refresh)));
    assert!(v.click("Join by code").is_none());
    v.click("ABC23");
    v.frame(vec![Event::Text("qrs34".into())]);
    assert!(
        matches!(v.click("Join by code"), Some(Action::Join(code, "code")) if code.0 == "QRS34")
    );
    v.net.lobbies.push(LobbySummary {
        code: LobbyCode("XYZ23".into()),
        name: "Sunday".into(),
        host_name: "Ada".into(),
        humans: 1,
        ai_opponents: 1,
        map: MapKind::Islands,
        opening: Opening::Random,
    });
    assert!(matches!(v.click("Join"), Some(Action::Join(code, "list")) if code.0 == "XYZ23"));
    v.click("Public lobby");
    assert!(v.form.public);
    assert!(matches!(v.click("Create Lobby"), Some(Action::Create)));
}

#[test]
fn classic_and_custom_rules_use_the_hosts_settings() {
    let mut v = Screen::new();
    v.enter(1);
    assert!(
        matches!(v.click("Classic"), Some(Action::Settings(s)) if s.victory == VictoryCondition::Classic)
    );
    v.click("Match rules");
    let fast = v.at("Fast");
    assert!(matches!(v.press(fast), Some(Action::Settings(s)) if s.rules.fast_economy));
    assert!(
        matches!(v.click("5 min"), Some(Action::Settings(s)) if s.rules.peace == shared::Peace::FiveMinutes)
    );
    v.click("Match setup");
    v.enter(2);
    v.click("Match rules");
    v.at("Normal");
    assert!(v.press(fast).is_none());
    assert!(!v.labels.iter().any(|(text, _)| text == "Fast"));
}

#[test]
fn only_host_changes_rules_and_starts_while_guests_can_choose_a_ruler() {
    let mut v = Screen::new();
    v.enter(1);
    let inland = v.at("Inland");
    let goals = v.at("Goals");
    let arrow = v.at("Twin Bays") + vec2(147., 0.);
    assert!(matches!(v.press(arrow), Some(Action::Settings(s)) if s.map == MapKind::Islands));
    assert!(
        matches!(v.press(inland), Some(Action::Settings(s)) if s.opening == Opening::Inland && s.map == MapKind::TwinBays)
    );
    assert!(matches!(v.press(goals), Some(Action::Settings(s)) if !s.goals));
    assert!(
        matches!(v.click("Hard"), Some(Action::Settings(s)) if s.difficulty == AiDifficulty::Hard)
    );
    assert!(
        matches!(v.click("Wonders"), Some(Action::Settings(s)) if s.victory == VictoryCondition::Wonders)
    );
    assert!(matches!(v.click("6"), Some(Action::Settings(s)) if s.ai_opponents == 6));
    assert!(matches!(v.click("Start Match"), Some(Action::Start)));
    v.enter(2);
    v.at("Waiting for the host to start the match");
    assert!(!v.labels.iter().any(|(text, _)| text == "Start Match"));
    for at in [arrow, inland, goals] {
        assert!(v.press(at).is_none());
    }
    let colours = v.at("Your colour");
    let taken = egui::pos2(640. - COLUMN + 22. + 175. + 22., colours.y);
    assert!(v.press(taken).is_none());
    assert!(matches!(v.press(taken+vec2(88.,0.)), Some(Action::Seat(c)) if c.colour == 2));
    v.click("Choose Empire & Leader");
    v.click("Roman Empire");
    v.click("Augustus");
    assert!(
        matches!(v.click("Apply"), Some(Action::Seat(c)) if c.colour == 1 && c.leader == Some(shared::LeaderId::new("augustus")))
    );
    assert!(matches!(v.click("Leave Lobby"), Some(Action::Leave)));
}

#[test]
fn chat_keeps_the_keyboard_and_waits_for_the_server_echo() {
    let mut v = Screen::new();
    v.enter(2);
    v.click("Message everyone, then press Enter");
    v.frame(vec![Event::Text("Ready".into())]);
    let enter = Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    assert!(matches!(v.frame(vec![enter]), Some(Action::Say(text)) if text == "Ready"));
    v.frame(vec![Event::Text("Again".into())]);
    assert_eq!(v.form.chat, "Again");
    assert!(v.net.chat.is_empty());
}

#[test]
fn compact_views_keep_actions_outside_the_scrollers() {
    let mut v = Screen::new();
    v.size = vec2(800., 600.) / 1.5;
    v.net.status = Status::Online;
    v.click("Join or host");
    assert!(v.form.join_or_host);
    v.at("Join by code");
    v.enter(1);
    v.click("Match settings");
    let map = v.at("Twin Bays");
    v.frame(vec![
        Event::PointerMoved(map),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -420.),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        },
    ]);
    for _ in 0..18 {
        v.frame(vec![]);
    }
    assert!(matches!(v.click("Goals"), Some(Action::Settings(s)) if !s.goals));
    assert!(matches!(v.click("Start Match"), Some(Action::Start)));
    v.click("Chat");
    v.at("Message everyone, then press Enter");
    v.click("Players");
    v.at("Player 2");
    assert!(matches!(v.click("Leave Lobby"), Some(Action::Leave)));
}

#[test]
fn long_names_do_not_cover_roles_codes_or_footer_actions() {
    let mut v = Screen::new();
    v.enter(1);
    let lobby = v.net.lobby.as_mut().unwrap();
    lobby.name = "W".repeat(MAX_NAME_CHARS);
    lobby.settings.ai_opponents = 0;
    lobby.seats = (1..=MAX_PLAYERS)
        .map(|i| SeatInfo {
            player: PlayerId(i),
            name: lobby.name.clone(),
            connected: i != 2,
            choice: SeatChoice {
                colour: i - 1,
                ..default()
            },
        })
        .collect();
    for size in [
        vec2(1280., 720.),
        vec2(800., 600.) / 1.5,
        vec2(640., 480.) / 1.5,
    ] {
        v.size = size;
        v.at("Start Match");
        let rect = |name: &str| v.labels.iter().find(|(label, _)| label == name).unwrap().1;
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for label in [
            "Leave Lobby",
            "Start Match",
            "Copy",
            "ABC23",
            "Host · You",
            "Reconnecting…",
        ] {
            let r = rect(label);
            assert!(screen.contains_rect(r), "{label} {r:?}");
            for (other, o) in &v.labels {
                if other != label {
                    assert!(!r.intersects(*o), "{label} overlaps {other} at {size:?}");
                }
            }
        }
    }
}
