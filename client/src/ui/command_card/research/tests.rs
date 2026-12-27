use super::super::tests::click_card;
use super::*;
use crate::settings::{HudLayout, Settings};
use crate::ui::{bar_layout, hud_bar, pointer_over_ui, ui_wants_pointer};
use egui::{Event, Modifiers, PointerButton};

/// The windows a match is played in, in points: the smallest, a laptop's at
/// an interface scale of 150% and at 100%, 720p, and a large one.
const SCREENS: [(f32, f32); 5] = [
    (800., 480.),
    (960., 505.),
    (1440., 757.),
    (1280., 720.),
    (2560., 1300.),
];

/// Every building that researches, but for the gates.
fn researchers() -> Vec<BuildingType> {
    let defs = &sim::GameData::embedded().building_defs.buildings;
    let found = defs.iter().filter(|def| def.researches);
    found.map(|def| def.building_type).collect()
}

/// A match on its first day, its player with enough of everything and
/// `known` researched, in `age`.
fn on_the_first_day(
    age: Option<&str>,
    known: &[&str],
    look: impl FnOnce(&SimSession, &PlayerSnapshot),
) {
    let mut session = SimSession::default();
    session.start_skirmish(20, 1, &shared::SkirmishSetup::default());
    let mut player = session.current.as_ref().unwrap().players[0].clone();
    player.resources = ResourceBundle::splat(2000);
    player.researched_techs = known.iter().map(|id| (*id).to_owned()).collect();
    if let Some(age) = age {
        player.current_age = shared::AgeId::new(age);
    }
    look(&session, &player);
}

fn lines_at(session: &SimSession, player: &PlayerSnapshot, here: BuildingType) -> Vec<Line> {
    let snapshot = session.current.as_ref().unwrap();
    let none = HashMap::new();
    lines(session, snapshot, player, 0, here, false, &none)
}

/// The Library's shelf on the first day.
fn library(look: impl FnOnce(&Shelf)) {
    on_the_first_day(None, &[], |session, player| {
        look(&Shelf {
            building: EntityId(1),
            lines: lines_at(session, player, BuildingType::Library),
            age: age_number(session.info.as_ref().unwrap(), player),
            notes: "",
        });
    });
}

fn hud_at(size: (f32, f32), hud_layout: HudLayout) -> (Rect, BarLayout) {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
    let settings = Settings {
        hud_layout,
        ..Settings::default()
    };
    (screen, bar_layout(screen, &settings))
}

/// The menu and the tree over the map, as a player sees and clicks them.
struct Desk<'a> {
    ctx: egui::Context,
    screen: Rect,
    hud: BarLayout,
    shelf: &'a Shelf<'a>,
    open: Option<EntityId>,
}

impl<'a> Desk<'a> {
    fn new(size: (f32, f32), layout: HudLayout, shelf: &'a Shelf<'a>, open: bool) -> Self {
        let (screen, hud) = hud_at(size, layout);
        Self {
            ctx: egui::Context::default(),
            screen,
            hud,
            shelf,
            open: open.then_some(shelf.building),
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Option<String> {
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(self.screen),
            events,
            ..Default::default()
        });
        let mode = if self.hud.map_slot.is_some() {
            HudLayout::Classic
        } else {
            HudLayout::Crown
        };
        let menu = self.hud.commands.width() - 2.0 * hud_bar::WELL_MARGIN.x;
        let mut ordered = None;
        let (hud, open, shelf) = (&self.hud, &mut self.open, self.shelf);
        hud_bar::show_panel(&self.ctx, "command_card", hud.commands, mode, |ui, _| {
            let tree = Tree {
                hud,
                open,
                live: true,
            };
            ordered = card(ui, menu, shelf, tree);
        });
        self.ctx.end_pass().drop_without_applying_deltas();
        ordered
    }

    /// Press and release `button` at `pos`. Returns the step ordered. The
    /// interface has the press: it doesn't fall through to the map.
    fn press(&mut self, pos: Pos2, button: PointerButton) -> Option<String> {
        let event = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![Event::PointerMoved(pos)]);
        let mut ordered = self.frame(vec![event(true)]);
        assert!(ui_wants_pointer(&self.ctx), "{button:?} leaked at {pos:?}");
        for events in [vec![event(false)], Vec::new()] {
            ordered = self.frame(events).or(ordered);
        }
        ordered
    }

    fn click(&mut self, pos: Pos2) -> Option<String> {
        self.press(pos, PointerButton::Primary)
    }

    /// Turn the mouse wheel over `pos`, and let the scrolling settle.
    fn scroll(&mut self, pos: Pos2, by: f32) {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        }]);
        assert!(pointer_over_ui(&self.ctx), "the map scrolls at {pos:?}");
        for _ in 0..30 {
            self.frame(Vec::new());
        }
    }

    fn tree(&self) -> tree::Layout {
        tree::Layout::of(self.screen, &self.hud, self.shelf.lines.len())
    }
}

#[test]
fn a_click_on_a_tile_orders_its_lines_next_step_in_every_window() {
    library(|shelf| {
        for size in SCREENS {
            for layout in [HudLayout::Crown, HudLayout::Classic] {
                let mut desk = Desk::new(size, layout, shelf, false);
                let menu = desk.hud.commands.shrink2(hud_bar::WELL_MARGIN);
                let mut found = Vec::new();
                for (x, y) in (0..11).flat_map(|x| (0..6).map(move |y| (x, y))) {
                    let at = vec2((x as f32 + 0.5) / 11.0, (y as f32 + 0.5) / 6.0);
                    let ordered = desk.click(menu.min + at * menu.size());
                    // The Tree button is there too: close what it opened.
                    desk.open = None;
                    if let Some(id) = ordered.filter(|id| !found.contains(id)) {
                        found.push(id);
                    }
                }
                found.sort();
                // The next age is locked, and stays so.
                assert_eq!(
                    found,
                    ["civic_1", "commerce_1", "military_1", "science_1"],
                    "{size:?} {layout:?}"
                );
            }
        }
    });
}

#[test]
fn research_beside_a_trainers_tiles_has_its_tree_too() {
    // Three lines of three upgrades each, as a barracks has, and a city's
    // two improvements, which are all there is.
    let known = ["military_1", "civic_1", "commerce_1", "science_1"];
    on_the_first_day(Some("medieval_age"), &known, |session, player| {
        for (here, tree) in [
            (BuildingType::Barracks, true),
            (BuildingType::TownCenter, false),
        ] {
            let shelf = Shelf {
                building: EntityId(1),
                lines: lines_at(session, player, here),
                age: 3,
                notes: "",
            };
            assert_eq!(shelf.has_tree(), tree, "{here:?}");
            for (menu, side) in [
                // The side of a menu as wide as this, beside three tiles.
                (626., vec2(346., 154.)),
                (456., vec2(249., 126.)),
                (351., vec2(189., 117.)),
            ] {
                let ready = shelf.lines.iter().map(Line::shown);
                let ready = ready.filter(|step| step.tile.enabled).count();
                assert!(ready > 0, "{here:?} has nothing to order");
                let mut found: Vec<String> = Vec::new();
                let mut opened = false;
                let hud = hud_at((1440., 757.), HudLayout::Crown).1;
                for (x, y) in (0..14).flat_map(|x| (0..6).map(move |y| (x, y))) {
                    let at = vec2((x as f32 + 0.5) / 14.0, (y as f32 + 0.5) / 6.0) * side;
                    let mut open = None;
                    click_card(side, at.to_pos2(), PointerButton::Primary, |ui| {
                        let tree = Tree {
                            hud: &hud,
                            open: &mut open,
                            live: true,
                        };
                        let area = Rect::from_min_size(Pos2::ZERO, side);
                        if let Some(id) = beside(ui, area, menu, &shelf, tree) {
                            if !found.contains(&id) {
                                found.push(id);
                            }
                        }
                    });
                    opened |= open.is_some();
                }
                assert_eq!(found.len(), ready, "{here:?} {side:?}: {found:?}");
                assert_eq!(opened, tree, "{here:?} {side:?}");
            }
        }
    });
}

#[test]
fn the_tree_button_opens_the_tree_and_closes_it_again() {
    library(|shelf| {
        for size in SCREENS {
            let mut desk = Desk::new(size, HudLayout::Crown, shelf, false);
            let menu = desk.hud.commands.shrink2(hud_bar::WELL_MARGIN);
            // After the last tile, or in the last place of six.
            let button = menu.right_bottom() - vec2(9.0, 20.0);
            assert_eq!(desk.click(button), None);
            assert_eq!(desk.open, Some(shelf.building), "{size:?}");
            assert_eq!(desk.click(button), None);
            assert_eq!(desk.open, None, "{size:?}");
        }
    });
}

#[test]
fn a_click_in_the_tree_orders_what_is_ready_and_nothing_else() {
    library(|shelf| {
        let mut desk = Desk::new((1440., 757.), HudLayout::Crown, shelf, true);
        let at = desk.tree();
        for (row, line) in shelf.lines.iter().enumerate() {
            for step in &line.steps {
                let place = at.cell(at.rows.top(), row, step.age).center();
                let wanted = step.tile.enabled.then(|| step.id.clone());
                assert_eq!(desk.click(place), wanted, "{}", step.id);
            }
        }
        assert_eq!(desk.open, Some(shelf.building), "it stays open");
    });
}

#[test]
fn the_tree_leaves_the_tabs_and_the_resources_free_and_its_pictures_large() {
    for size in SCREENS {
        for layout in [HudLayout::Crown, HudLayout::Classic] {
            let (screen, hud) = hud_at(size, layout);
            for lines in 1..=6 {
                let at = tree::Layout::of(screen, &hud, lines);
                let case = format!("{size:?} {layout:?} {lines}");
                assert!(screen.contains_rect(at.panel), "{case}");
                assert!(at.panel.bottom() <= hud.tabs.top(), "{case}");
                let resources = crate::ui::top_bar_depth(size.0);
                assert!(at.panel.top() >= resources, "{case}: {:?}", at.panel);
                assert!(at.panel.contains_rect(at.rows), "{case}");
                assert!(at.side >= 38.0, "{case}: {} is only a smudge", at.side);
                let last = at.cell(at.rows.top(), 0, 8);
                assert!(last.right() <= at.rows.right() + 0.5, "{case}");
            }
        }
    }
}

/// A step in each of the ways it can stand: one that is done has no other.
fn standings(step: &Step) -> Vec<Step> {
    if step.tile.done {
        return vec![step.clone()];
    }
    let with = |change: fn(&mut Tile)| {
        let mut step = step.clone();
        change(&mut step.tile);
        step
    };
    vec![
        step.clone(),
        with(|tile| (tile.blocker, tile.subtitle) = (None, String::new())),
        with(|tile| {
            tile.blocker = None;
            tile.short = tile.price.unwrap_or_default();
        }),
        with(|tile| (tile.selected, tile.progress) = (true, Some(0.4))),
        with(|tile| tile.selected = true),
    ]
}

#[test]
fn the_words_on_a_tile_stay_inside_it() {
    // Tall tiles in a large, a narrower and a low menu, and those lying on
    // their sides: at an interface scale of 150%, in the smallest window, and
    // beside a trainer's tiles there.
    let sizes = [
        vec2(116., 186.),
        vec2(92., 154.),
        vec2(116., 110.),
        vec2(226., 48.),
        vec2(173., 45.),
        vec2(167., 36.),
    ];
    on_the_first_day(None, &[], |session, player| {
        for here in researchers() {
            for line in lines_at(session, player, here) {
                for step in line.steps.iter().flat_map(standings) {
                    // As many as it takes for marks.
                    let steps = vec![step; line.steps.len().min(2)];
                    let shelf = Shelf {
                        building: EntityId(1),
                        lines: vec![Line {
                            steps,
                            ..line.clone()
                        }],
                        age: 1,
                        notes: "",
                    };
                    for size in sizes {
                        let area = Rect::from_min_size(pos2(10., 10.), size);
                        let words = texts(|ui| {
                            if size.y > 100. {
                                standing(
                                    ui,
                                    area,
                                    &[(&shelf.lines[0], &shelf.lines[0].steps[0])],
                                    size.x,
                                );
                            } else {
                                lying(
                                    ui,
                                    area,
                                    &[(&shelf.lines[0], &shelf.lines[0].steps[0])],
                                    false,
                                );
                            }
                        });
                        let id = &shelf.lines[0].steps[0].id;
                        // The name, and why not or for how much: a long
                        // price may be left to the tooltip on the lowest.
                        let least = if size.y > 40. { 2 } else { 1 };
                        assert!(words.len() >= least, "{id} at {size:?}: {words:?}");
                        let title = &shelf.lines[0].steps[0].tile.title;
                        let named = words.iter().any(|(text, _)| text == title);
                        assert!(named, "{id} at {size:?} is cut short: {words:?}");
                        // The tutorial's outline covers none of them. It is
                        // never on the lowest, which a trainer's side has.
                        let clear = if size.y > 40. { GLOW_IN } else { 2. };
                        for (text, at) in words {
                            let case = format!("{id} at {size:?}: {text:?} {at:?}");
                            assert!(area.shrink(clear).contains_rect(at), "{case}");
                            // Beside the picture, not over it.
                            let beside = size.y > 100. || at.left() > area.left() + size.y;
                            assert!(beside, "{case}");
                        }
                    }
                }
            }
        }
    });
}

/// Every text `draw` paints, with a "…" if it is cut short, and where.
fn texts(mut draw: impl FnMut(&mut Ui)) -> Vec<(String, Rect)> {
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    // An area is measured in its first frame and shown in its next.
    for _ in 0..2 {
        ctx.begin_pass(egui::RawInput::default());
        egui::Area::new(egui::Id::new("card")).show(&ctx, |ui| draw(ui));
        let output = ctx.end_pass();
        let texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if !text.galley.text().is_empty() => {
                    let cut = if text.galley.elided { "…" } else { "" };
                    let words = format!("{}{cut}", text.galley.text());
                    Some((words, text.visual_bounding_rect()))
                }
                _ => None,
            });
        found = texts.collect();
        output.drop_without_applying_deltas();
    }
    found
}

#[test]
fn neither_clicks_nor_scrolling_on_the_tree_reach_the_map() {
    library(|shelf| {
        for size in SCREENS {
            for layout in [HudLayout::Crown, HudLayout::Classic] {
                let mut desk = Desk::new(size, layout, shelf, true);
                let at = desk.tree();
                let panel = at.panel.shrink(1.0);
                // Its corners, between two pictures, a name and a numeral.
                let gap = at.cell(at.rows.top(), 0, 2).right_center() + vec2(1.5, 0.0);
                for pos in [
                    panel.left_top(),
                    panel.right_top(),
                    panel.left_bottom(),
                    panel.right_bottom(),
                    gap,
                    at.rows.left_top() + vec2(10.0, 10.0),
                    panel.center_top() + vec2(0.0, 12.0),
                ] {
                    use PointerButton::{Middle, Primary, Secondary};
                    for button in [Primary, Secondary, Middle] {
                        assert_eq!(desk.press(pos, button), None, "{pos:?}");
                    }
                    desk.scroll(pos, -20.0);
                }
                assert_eq!(desk.open, Some(shelf.building), "{size:?}");
            }
        }
    });
}

#[test]
fn in_the_smallest_window_the_tree_scrolls_to_its_last_line() {
    library(|shelf| {
        let mut desk = Desk::new((800., 480.), HudLayout::Crown, shelf, true);
        let at = desk.tree();
        // Science is now just above the locked Projects row.
        let first = at.cell(at.rows.top(), 4, 1);
        assert!(first.top() > at.rows.bottom() - 1.0);
        desk.scroll(at.rows.center(), -400.0);
        let last = Rect::from_min_size(
            pos2(first.left(), at.rows.bottom() - first.height()),
            first.size(),
        );
        assert_eq!(desk.click(last.center()), None);
        let science = last.center() - vec2(0., at.cell(0., 1, 1).top());
        assert_eq!(desk.click(science).as_deref(), Some("science_1"));
        // And back up to the ages: the first of them is long done.
        desk.scroll(at.rows.center(), 400.0);
        let military = at.cell(at.rows.top(), 1, 1).center();
        assert_eq!(desk.click(military).as_deref(), Some("military_1"));
    });
}

#[test]
fn escape_closes_the_tree_before_it_does_anything_else() {
    use crate::game_state::{handle_pause_input, GameState};
    use crate::input::{BuildingPlacementState, InputState, SelectionState};
    use crate::ui::{BattleNews, ChatBox, DevConsole};
    use bevy::prelude::*;
    let app = |state: BuildingPlacementState| {
        let (mut app, _, _) = crate::camera::motion_tests::camera_app();
        app.insert_non_send(SimSession::default())
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::render::MoveMarkerQueue>()
            .init_resource::<InputState>()
            .init_resource::<SelectionState>()
            .init_resource::<DevConsole>()
            .init_resource::<ChatBox>()
            .init_resource::<BattleNews>()
            .init_resource::<NextState<GameState>>()
            .insert_resource(state)
            .add_systems(
                Update,
                (handle_pause_input, crate::input::handle_pointer).chain(),
            );
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::Escape);
        app
    };
    // What is still open after a press, and whether the match is paused.
    let press = |app: &mut App| {
        app.update();
        let state = app.world().resource::<BuildingPlacementState>();
        let next = app.world().resource::<NextState<GameState>>();
        (
            state.research_tree.is_some(),
            state.catalog_focus.is_some(),
            matches!(next, NextState::Pending(GameState::Paused)),
        )
    };
    let tree = || BuildingPlacementState {
        research_tree: Some(EntityId(7)),
        ..default()
    };
    let mut alone = app(tree());
    assert_eq!(press(&mut alone), (false, false, false));
    assert_eq!(press(&mut alone), (false, false, true));
    // First of all that is open, and only that.
    let mut both = app(BuildingPlacementState {
        catalog_focus: Some(BuildingType::Farm),
        ..tree()
    });
    assert_eq!(press(&mut both), (false, true, false));
}

#[test]
fn the_tree_closes_when_its_building_is_no_longer_selected() {
    use crate::input::SelectionState;
    use shared::{EntityType, UnitType};
    on_the_first_day(None, &[], |session, player| {
        let mut world = WorldSnapshot::clone(session.current.as_ref().unwrap());
        let find = |world: &WorldSnapshot, kind| {
            let mut own = world.entities.iter().filter(|e| e.owner == Some(player.id));
            own.find(|e| e.entity_type == kind).unwrap().clone()
        };
        let city = find(&world, EntityType::Building(BuildingType::TownCenter));
        let citizen = find(&world, EntityType::Unit(UnitType::Citizen)).id;
        let [library, another, barracks] = [
            (9001, BuildingType::Library),
            (9002, BuildingType::Library),
            (9003, BuildingType::Barracks),
        ]
        .map(|(id, kind)| {
            let mut built = city.clone();
            (built.id, built.entity_type) = (EntityId(id), EntityType::Building(kind));
            world.entities.push(built);
            EntityId(id)
        });
        let kept = |tree, selected| {
            let selection = SelectionState {
                selected,
                active_player: player.id,
            };
            super::super::choose_card(&world, &selection, session, None).keeps_open(tree)
        };
        for here in [library, barracks] {
            assert_eq!(kept(Some(here), vec![here]), Some(here));
            assert_eq!(kept(None, vec![here]), None, "none opens by itself");
        }
        for others in [vec![], vec![another], vec![barracks], vec![citizen]] {
            assert_eq!(kept(Some(library), others.clone()), None, "{others:?}");
        }
    });
}

#[test]
fn every_building_shows_all_there_is_to_research_there() {
    on_the_first_day(None, &[], |session, player| {
        let tree = session.info.as_ref().unwrap().tech_tree();
        let mut shown = Vec::new();
        for here in researchers() {
            let lines = lines_at(session, player, here);
            assert_eq!(lines.len(), count(tree, here), "{here:?}");
            assert!(!lines.is_empty(), "{here:?} has nothing to research");
            for step in lines.iter().flat_map(|line| &line.steps) {
                let tile = &step.tile;
                assert!(!tile.about.is_empty(), "{} says nothing", step.id);
                // Whoever can't order it is told why, and what it costs.
                if !tile.done && !tile.enabled {
                    assert!(tile.blocker.is_some(), "{} won't say why", step.id);
                }
                assert!(tile.done || tile.price.is_some(), "{}", step.id);
                shown.push(step.id.clone());
            }
        }
        let ages = tree.ages.iter().map(|age| age.id.clone());
        let mut all: Vec<_> = ages
            .chain(tree.techs.iter().map(|tech| tech.id.clone()))
            .collect();
        shown.sort();
        all.sort();
        assert_eq!(shown, all);
    });
}

#[test]
fn library_and_city_cards_keep_tracks_and_improvements_separate() {
    let steps = |line: &Line| -> Vec<String> {
        let ids = line.steps.iter().map(|step| step.id.clone());
        ids.collect()
    };
    let known = ["military_1", "commerce_1"];
    on_the_first_day(None, &known, |session, player| {
        let mut player = player.clone();
        let tree = session.info.as_ref().unwrap().tech_tree();
        let city = lines_at(session, &player, BuildingType::TownCenter);
        assert!(city.iter().all(|line| !line.shown().tile.enabled));
        let library = lines_at(session, &player, BuildingType::Library);
        assert_eq!(library.len(), 6);
        assert_eq!(library[5].kind, Kind::Projects { unlocked: false });
        assert_eq!(library[5].steps.len(), 4);
        assert!(library[..5]
            .iter()
            .all(|line| line.steps.len() == tree.ages.len()));
        let ages = &library[0];
        assert_eq!((ages.kind, ages.shown().level), (Kind::Ages, 2));
        assert!(!ages.shown().tile.enabled);
        assert_eq!(ages.shown().tile.subtitle, "2 of 3 tracks done");
        player.researched_techs.push("civic_1".into());
        let library = lines_at(session, &player, BuildingType::Library);
        assert!(library[0].shown().tile.enabled);

        player.current_age = shared::AgeId::new("classical_age");
        let city = lines_at(session, &player, BuildingType::TownCenter);
        let city: Vec<_> = city.iter().map(|line| (line.kind, steps(line))).collect();
        assert_eq!(
            city,
            [
                (Kind::Alone, vec!["masonry".to_owned()]),
                (Kind::Alone, vec!["tools".to_owned()])
            ]
        );
        player
            .researched_techs
            .extend(["masonry".into(), "tools".into(), "science_1".into()]);
        let library = lines_at(session, &player, BuildingType::Library);
        assert_eq!(library[0].shown().tile.subtitle, "0 of 3 tracks done");
    });
}

#[test]
fn projects_open_together_on_the_card_and_in_the_tree() {
    on_the_first_day(Some("information_age"), &[], |session, original| {
        let mut player = original.clone();
        let tree = session.info.as_ref().unwrap().tech_tree();
        let snapshot = session.current.as_ref().unwrap();
        let shelf = |player: &PlayerSnapshot, world: &WorldSnapshot| Shelf {
            building: EntityId(1),
            lines: lines(
                session,
                world,
                player,
                55,
                BuildingType::Library,
                false,
                &HashMap::new(),
            ),
            age: 8,
            notes: "",
        };
        player.researched_techs = tree
            .techs
            .iter()
            .filter(|t| t.library_level() && t.id != "civic_3")
            .map(|t| t.id.clone())
            .collect();
        let locked = shelf(&player, snapshot);
        assert!(locked
            .lines
            .last()
            .unwrap()
            .steps
            .iter()
            .all(|step| step.tile.blocker.is_some()));
        assert!(menu_tiles(&locked.lines)
            .iter()
            .any(|(_, step)| step.id == "civic_3"));
        player.researched_techs.push("civic_3".into());
        let ready = shelf(&player, snapshot);
        let tiles = menu_tiles(&ready.lines);
        assert_eq!(tiles.len(), 4);
        let mut desk = Desk::new((1440., 757.), HudLayout::Crown, &ready, true);
        let at = desk.tree();
        let row = ready.lines.len() - 1;
        for (index, (_, step)) in tiles.iter().enumerate() {
            assert!(step.tile.enabled && step.tile.tooltip.contains("any order"));
            assert_eq!(
                step.tile.price,
                Some(tree.research_price(&step.id, 55).unwrap().0)
            );
            for column in [index * 2 + 1, index * 2 + 2] {
                let pos = at.cell(at.rows.top(), row, column).center();
                assert_eq!(desk.click(pos).as_deref(), Some(step.id.as_str()));
            }
        }
        for size in SCREENS {
            for layout in [HudLayout::Classic, HudLayout::Crown] {
                let mut desk = Desk::new(size, layout, &ready, false);
                let menu = desk.hud.commands.shrink2(hud_bar::WELL_MARGIN);
                let mut found = std::collections::BTreeSet::new();
                for (x, y) in (0..8).flat_map(|x| (0..6).map(move |y| (x, y))) {
                    let point = vec2((x as f32 + 0.5) / 8., (y as f32 + 0.5) / 6.);
                    if let Some(id) = desk.click(menu.min + menu.size() * point) {
                        found.insert(id);
                    }
                    desk.open = None;
                }
                assert_eq!(found.len(), 4, "{size:?} {layout:?} {found:?}");
            }
        }
        let mut world = snapshot.clone();
        let building = world
            .entities
            .iter_mut()
            .find(|e| e.owner == Some(player.id))
            .unwrap();
        let items = tiles[..2]
            .iter()
            .map(|(_, step)| shared::QueueItem {
                kind: QueueKind::Research(step.id.clone()),
                ticks_remaining: 540,
                total_ticks: 1080,
            })
            .collect();
        building.production_queue = Some(shared::ProductionQueueState { items, rally: None });
        player.researched_techs.push(tiles[2].1.id.clone());
        player.resources = ResourceBundle::ZERO;
        let busy = shelf(&player, &world);
        let states: Vec<_> = menu_tiles(&busy.lines)
            .iter()
            .map(|(_, step)| Stand::of(&step.tile))
            .collect();
        assert_eq!(
            states,
            [
                Stand::UnderWay(0.5),
                Stand::Queued,
                Stand::Done,
                Stand::Short
            ]
        );
    });
}

#[test]
fn a_tile_says_in_few_words_what_its_research_does() {
    let info = MatchInfo::new(1, &shared::SkirmishSetup::default(), Default::default());
    let tree = info.tech_tree();
    let said = |id: &str| in_short(tree.get_tech(id).unwrap(), &info.unlocked_by(id));
    assert_eq!(said("civic_1"), "+1 city\nBorders 2 further");
    assert_eq!(said("commerce_1"), "New: 3 buildings\n+200 storage");
    assert_eq!(said("tools"), "+10% food, wood and stone");
    assert_eq!(said("granary_2"), "Farms produce 75% more");
    assert_eq!(
        said("taxation_1"),
        "A gold a minute for every 60 tiles of land"
    );
    assert_eq!(said("infantry_2"), "Hoplites become Pikemen");
    for tech in &tree.techs {
        for line in said(&tech.id).lines() {
            let length = line.chars().count();
            assert!((4..=48).contains(&length), "{}: {line}", tech.id);
        }
    }
}

#[test]
fn upgrade_previews_follow_the_signature_in_both_directions() {
    let mut session = SimSession::default();
    let setup = shared::SkirmishSetup {
        rulers: vec![Some(shared::Ruler {
            empire: "british".into(),
            leader: "elizabeth".into(),
        })],
        ..Default::default()
    };
    session.start_skirmish(20, 1, &setup);
    let player = &session.current.as_ref().unwrap().players[0];
    let lines = lines_at(&session, player, BuildingType::Barracks);
    let step = |id: &str| {
        &lines
            .iter()
            .flat_map(|line| &line.steps)
            .find(|s| s.id == id)
            .unwrap()
            .tile
    };
    let bows = step("archer_2");
    assert!(bows.signature);
    assert_eq!(bows.about, "Slinger to English Longbowman");
    assert!(bows.tooltip.contains("Medieval Age"));
    assert!(bows.tooltip.contains("+0.5 range"));
    let guns = step("archer_3");
    assert!(!guns.signature);
    assert_eq!(guns.about, "English Longbowman to Rifleman");
    assert_eq!(step("infantry_2").about, "Hoplites become Pikemen");

    let stable = lines_at(&session, player, BuildingType::Stable);
    let tanks = &stable
        .iter()
        .flat_map(|line| &line.steps)
        .find(|s| s.id == "cavalry_4")
        .unwrap()
        .tile;
    assert!(tanks.signature);
    assert_eq!(tanks.about, "Cuirassier to Churchill Tank");
    assert!(tanks.tooltip.contains("Modern Age"));
    assert!(tanks.tooltip.contains("+1 armour"));
    assert_eq!(
        session
            .info
            .as_ref()
            .unwrap()
            .signature_art(Some(player.id), shared::UnitType::Cavalry, 4),
        Some(shared::SignatureArt::Churchill)
    );
}
