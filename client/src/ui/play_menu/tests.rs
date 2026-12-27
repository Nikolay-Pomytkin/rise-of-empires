use super::*;
use egui::{Event, Modifiers, Pos2};

fn last() -> LastMatch {
    let mut setup = shared::SkirmishSetup::against_ai(5, AiDifficulty::Hard);
    setup.rulers.push(Some(shared::Ruler {
        empire: shared::EmpireId::new("romans"),
        leader: LeaderId::new("augustus"),
    }));
    setup.map = MapKind::TwinBays;
    setup.opening = Opening::Inland;
    setup.victory = VictoryCondition::Wonders;
    setup.requirements = false;
    setup.goals = false;
    LastMatch { setup, color: 6 }
}

#[test]
fn returning_players_keep_their_choices_but_get_a_fresh_seed() {
    let empires = sim::load_empire_data();
    let saved = last();
    let mut view = Setup::new(&empires, Some(&saved));
    assert!(matches!(view.page, Page::Match));
    assert_eq!(view.draft.skirmish_setup(), saved.setup);
    assert_eq!(view.draft.color, 6);
    assert_ne!(
        view.draft.seed,
        Setup::new(&empires, Some(&saved)).draft.seed
    );
    assert_eq!(view.navigate(Action::Back), Some(Action::Back));
}

#[test]
fn stale_rulers_and_unplayable_settings_return_to_empire_selection() {
    let empires = sim::load_empire_data();
    let mut bad = last();
    bad.setup.rulers[0].as_mut().unwrap().leader = LeaderId::new("pericles");
    let mut solo = last();
    solo.setup.difficulty = AiDifficulty::Peaceful;
    let mut open = last();
    open.setup.map = MapKind::Open;
    let mut invalid = last();
    invalid.color = 255;
    for saved in [bad, solo, open, invalid] {
        let view = Setup::new(&empires, Some(&saved));
        assert!(matches!(view.page, Page::Empire));
        assert!(view.draft.is_ready());
        assert_eq!(view.draft.color, 0);
    }
    let mut empty = Setup::new(&EmpireData::default(), None);
    assert_eq!(empty.navigate(Action::Next), None);
    assert!(matches!(empty.page, Page::Empire));
    assert_eq!(empty.navigate(Action::Load), Some(Action::Load));
}

struct Screen {
    ctx: egui::Context,
    panel: Setup,
    data: EmpireData,
    size: egui::Vec2,
}

impl Screen {
    fn new() -> Self {
        let data = sim::load_empire_data();
        Self {
            ctx: default(),
            panel: Setup::new(&data, None),
            data,
            size: vec2(1280., 720.),
        }
    }
    fn frame(&mut self, events: Vec<Event>) -> (Option<Action>, Vec<(String, Rect)>) {
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..default()
        });
        let action = self
            .panel
            .draw(&self.ctx, &self.data, &Art::default())
            .and_then(|a| self.panel.navigate(a));
        let output = self.ctx.end_pass();
        let mut text = Vec::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if shape.clip_rect.intersects(rect) {
                    text.push((t.galley.text().to_owned(), rect));
                }
            }
        }
        output.drop_without_applying_deltas();
        (action, text)
    }
    fn click(&mut self, label: &str) -> Option<Action> {
        self.frame(vec![]);
        let items = self.frame(vec![]).1;
        let pos = items
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("Missing {label}: {items:?}"))
            .1
            .center();
        self.frame(vec![Event::PointerMoved(pos)]);
        let click = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![click(true)]);
        self.frame(vec![click(false)]).0
    }
}

#[test]
fn classic_custom_rules_survive_setup_and_returning() {
    let mut view = Screen::new();
    view.click("Continue");
    view.click("Classic");
    view.click("0");
    assert!(view
        .frame(vec![])
        .1
        .iter()
        .any(|(s, _)| s.contains("Solo practice")));
    view.click("1");
    view.click("Match rules");
    view.click("Stocked");
    view.click("10 min");
    view.click("Fast");
    view.click("Match setup");
    let mut saved = last();
    saved.setup = view.panel.draft.skirmish_setup();
    let rules = saved.setup.rules;
    assert_eq!(rules.stock, shared::StartingStock::Stocked);
    assert_eq!(rules.peace, shared::Peace::TenMinutes);
    assert!(rules.fast_economy);
    assert_eq!(Setup::new(&view.data, Some(&saved)).draft.rules, rules);
    view.panel.draft.tutorial = true;
    assert_eq!(
        view.panel.draft.skirmish_setup().rules,
        shared::MatchRules::default()
    );
}

#[test]
fn real_clicks_edit_cancel_and_launch_the_previewed_match() {
    let mut view = Screen::new();
    let seed = view.panel.draft.seed;
    assert_eq!(view.click("Load Game"), Some(Action::Load));
    view.click("Roman Empire");
    view.click("Augustus");
    view.click("Continue");
    assert!(matches!(view.panel.page, Page::Match));
    view.click("0");
    view.click("Hard");
    assert_eq!(view.panel.draft.difficulty, AiDifficulty::Medium);
    view.click("5");
    view.click("Hard");
    view.click("Wonders");
    view.click("Building requirements");
    view.click("Goals");
    view.click("Inland");
    view.click("Islands");
    assert!(matches!(view.panel.page, Page::Maps(_)));
    view.click("Twin Bays");
    view.click("Use Map");
    view.click("Change");
    view.click("Greek City-States");
    view.click("Pericles");
    view.click("Cancel");
    view.click("Twin Bays");
    view.click("Islands");
    view.click("Back");
    assert_eq!(view.panel.draft.skirmish_setup(), last().setup);
    assert_eq!(view.panel.draft.seed, seed);
    view.click("Change");
    view.click("Greek City-States");
    view.click("Pericles");
    view.click("Apply");
    assert_eq!(
        view.panel.draft.selected_leader,
        Some(LeaderId::new("pericles"))
    );
    assert_eq!(view.panel.draft.map, MapKind::TwinBays);
    assert_eq!(view.panel.draft.seed, seed);
    assert_eq!(view.click("Start Game"), Some(Action::Next));
    view.click("Back");
    assert!(matches!(view.panel.page, Page::Empire));
}

#[test]
fn every_empire_fits_and_a_small_window_keeps_the_main_buttons() {
    let mut view = Screen::new();
    for e in view.data.clone().all_empires() {
        rulers::choose(&mut view.panel.draft, e);
        view.frame(vec![]);
        let text = view.frame(vec![]).1;
        let footer = text.iter().find(|(s, _)| s == "Continue").unwrap().1.top();
        for l in &e.leaders {
            assert!(text.iter().any(|(s, _)| s == &l.name));
            let perks = crate::ui::leader_medallion::bonus_lines(l).join("\n");
            let r = text.iter().find(|(s, _)| s == &perks).unwrap().1;
            assert!(r.bottom() < footer - 8., "{} {r:?}", l.name);
        }
    }
    for size in [vec2(720., 480.), vec2(390., 570.)] {
        view.size = size;
        for page in [Page::Empire, Page::Match, Page::Maps(MapKind::Islands)] {
            view.panel.page = page;
            view.frame(vec![]);
            let texts = view.frame(vec![]).1;
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            if matches!(view.panel.page, Page::Empire) {
                for empire in view.data.all_empires() {
                    let r = texts.iter().find(|(s, _)| s == &empire.name).unwrap().1;
                    assert!(screen.contains_rect(r), "{} {r:?}", empire.name);
                }
            }
            for label in [
                "Back",
                match view.panel.page {
                    Page::Match => "Start Game",
                    Page::Maps(_) => "Use Map",
                    _ => "Continue",
                },
            ] {
                let rect = texts.iter().find(|(s, _)| s == label).unwrap().1;
                assert!(screen.contains_rect(rect));
            }
        }
    }
}

#[test]
fn both_signature_names_fit_above_the_leaders_even_on_a_narrow_banner() {
    let mut view = Screen::new();
    for size in [vec2(1280., 720.), vec2(720., 480.), vec2(390., 570.)] {
        view.size = size;
        for e in view.data.clone().all_empires() {
            rulers::choose(&mut view.panel.draft, e);
            view.frame(vec![]);
            let text = view.frame(vec![]).1;
            let leaders = text
                .iter()
                .find(|(s, _)| s == "Choose your leader")
                .unwrap()
                .1;
            let mut previous = 0.;
            for spec in &e.unique_units {
                let rect = text
                    .iter()
                    .find(|(s, _)| s.starts_with(&spec.name))
                    .unwrap()
                    .1;
                assert!(
                    rect.top() >= previous && rect.bottom() < leaders.top(),
                    "{} {size:?} {rect:?}",
                    spec.name
                );
                assert!(rect.left() > 0. && rect.right() < size.x);
                previous = rect.bottom();
            }
        }
    }
}
