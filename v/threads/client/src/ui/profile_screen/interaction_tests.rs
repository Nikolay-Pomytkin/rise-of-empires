//! Exercise the actual controls, including the ones that move at narrow widths.
//! Stop at the returned intent so no click touches the account server.

use super::*;
use egui::{vec2, Event, Pos2, Rect};

struct View {
    ctx: egui::Context,
    size: egui::Vec2,
    account: Account,
    screen: ProfileScreen,
}

impl View {
    fn new(width: f32, height: f32) -> Self {
        let mut account = Account::load_or_make();
        account.told(protocol::history::AccountInfo {
            email: Some("averylongaddress.with.many.components@example.com".into()),
            signin: true,
            ..default()
        });
        let entry = Entry {
            id: MatchId(5),
            kind: Kind::Multiplayer,
            started_at: 0,
            seconds: 2730,
            map: "islands".into(),
            victory: "capital".into(),
            difficulty: "medium".into(),
            opening: String::new(),
            outcome: Outcome::Won,
            resigned: false,
            empire: "Rome".into(),
            leader: "Augustus".into(),
            rivals: vec![],
            console: false,
            ending: Ending::Decided,
        };
        Self {
            ctx: default(),
            size: vec2(width, height),
            account,
            screen: ProfileScreen {
                list: Fetch::Got(HistoryPage {
                    entries: vec![entry],
                    more: true,
                    summary: default(),
                }),
                ..default()
            },
        }
    }

    fn frame(&self, events: Vec<Event>) -> (Back, Vec<(String, Rect)>) {
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..default()
        });
        let action = overview::draw(
            &self.ctx,
            &self.screen,
            &self.account,
            &Names {
                empires: None,
                ages: &[],
            },
            None,
            |_| None,
        );
        let output = self.ctx.end_pass();
        let mut items = vec![];
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if shape.clip_rect.intersects(rect) {
                    items.push((t.galley.text().to_owned(), rect));
                }
            }
        }
        output.drop_without_applying_deltas();
        (action, items)
    }

    fn click(&self, text: &str) -> Back {
        self.frame(vec![]);
        let items = self.frame(vec![]).1;
        let pos = items
            .iter()
            // A filter can also be a sidebar heading or a match's mode.
            .filter(|(s, _)| s == text)
            .min_by(|(_, a), (_, b)| a.top().total_cmp(&b.top()))
            .unwrap_or_else(|| panic!("Missing {text} in {items:?}"))
            .1
            .center();
        let click = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![click(true)]);
        self.frame(vec![click(false)]).0
    }
}

#[test]
fn profile_actions_survive_a_narrow_window() {
    for (width, height) in [(1440., 900.), (820., 600.), (360., 490.)] {
        let mut v = View::new(width, height);
        assert!(matches!(v.click("Augustus"), Back::Open(MatchId(5))));
        assert!(matches!(
            v.click("Single-player"),
            Back::Filter(Some(Kind::Single))
        ));
        assert!(matches!(v.click("Older"), Back::Page(1)));
        assert!(matches!(v.click("Newer"), Back::Stay));
        assert!(matches!(v.click("Main menu"), Back::ToMenu));
        if width < 900. {
            assert!(matches!(
                v.click("Stats & account"),
                Back::Tab(Tab::Account)
            ));
            v.screen.tab = Tab::Account;
        }
        assert!(matches!(v.click("Manage account"), Back::Account));
        v.account.told(protocol::history::AccountInfo {
            signin: true,
            ..default()
        });
        assert!(matches!(v.click("Sign in"), Back::SignIn));
    }
}

#[test]
fn retry_and_previous_page_are_reachable_without_rows() {
    let mut v = View::new(1120., 640.);
    v.screen.offset = protocol::history::PAGE_ENTRIES;
    v.screen.list = Fetch::Got(HistoryPage {
        entries: vec![],
        more: false,
        summary: default(),
    });
    assert!(matches!(v.click("Newer"), Back::Page(0)));
    v.screen.list = Fetch::Failed {
        why: "Offline".into(),
        status: 0,
    };
    assert!(matches!(v.click("Try again"), Back::Retry));
}

#[test]
fn results_keep_replay_controls_above_the_bottom_edge() {
    for (width, height) in [(1280., 720.), (370., 470.), (320., 385.)] {
        let mut v = View::new(width, height);
        let Fetch::Got(page) = &v.screen.list else {
            unreachable!()
        };
        let mut opened = Opened::new(MatchId(5), 0);
        opened.fetch = Fetch::Got(MatchDetail {
            entry: page.entries[0].clone(),
            requirements: true,
            goals: true,
            game_version: "1".into(),
            players: vec![],
            timeline: None,
            replay_bytes: Some(40),
        });
        v.screen.opened = Some(opened);
        assert!(matches!(v.click("Back"), Back::ToList));
        assert!(matches!(
            v.click("Watch replay"),
            Back::Replay(ReplayAction::Watch)
        ));
        assert!(matches!(
            v.click("Download replay"),
            Back::Replay(ReplayAction::Download)
        ));
    }
}
