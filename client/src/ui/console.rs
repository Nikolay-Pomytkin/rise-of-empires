//! Developer console: a command line over the map, opened and closed with
//! the `~` key. Single-player only: it stays shut in a multiplayer match.
//!
//! A command that changes the match is sent to the sim as a stamped
//! [`GameCommand`], like any other order. The console never writes sim state
//! itself.

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::{GameCommand, ResourceBundle, ResourceType};

use super::hud_bar::{bar_layout, BarLayout};
use super::theme::{self, palette};
use crate::session::SimSession;
use crate::settings::Settings;

/// The console is as wide as the command section below it. On a small
/// window, where that section shrinks, it is no narrower than this: wide
/// enough for most lines not to wrap.
const MIN_WIDTH: f32 = 420.0;
/// Space between the console and what it stands on or beside.
const GAP: f32 = 8.0;
/// The log shows this many lines; older ones are dropped.
const LOG_LINES: usize = 8;

#[derive(Resource, Default)]
pub struct DevConsole {
    /// While open, the console has the keyboard: hotkeys and camera keys
    /// wait until it closes.
    pub open: bool,
    input: String,
    log: Vec<Line>,
    /// Commands entered so far, oldest first, recalled with the arrow keys.
    history: Vec<String>,
    /// The entry of `history` being recalled, if any.
    recalled: Option<usize>,
}

struct Line {
    text: String,
    color: egui::Color32,
}

impl DevConsole {
    fn print(&mut self, text: impl Into<String>, color: egui::Color32) {
        self.log.push(Line {
            text: text.into(),
            color,
        });
        let extra = self.log.len().saturating_sub(LOG_LINES);
        self.log.drain(..extra);
    }

    /// Step through the history: `-1` for the command before, `1` for the
    /// one after. Past the newest, the line is empty again.
    fn recall(&mut self, step: isize) {
        let newest = self.history.len();
        let at = self.recalled.unwrap_or(newest);
        let next = at.saturating_add_signed(step).min(newest);
        self.recalled = (next < newest).then_some(next);
        self.input = self.history.get(next).cloned().unwrap_or_default();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ConsoleCommand {
    Give(ResourceBundle),
    Help,
}

const GIVE_USAGE: &str = "give <resource|all> <amount>";

/// Every resource by name, for the help and for a mistyped one.
fn resource_list() -> String {
    let names: Vec<&str> = ResourceType::ALL.iter().map(|r| r.word()).collect();
    format!("Resources: {}", names.join(", "))
}

/// Read one line typed into the console. The error is what to tell the
/// player, one log line per line of text.
fn parse(line: &str) -> Result<ConsoleCommand, String> {
    let line = line.to_lowercase();
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["help"] => Ok(ConsoleCommand::Help),
        ["give", what, amount] => {
            let wanted: Vec<ResourceType> = ResourceType::ALL
                .into_iter()
                .filter(|resource| *what == "all" || *what == resource.word())
                .collect();
            if wanted.is_empty() {
                return Err(format!("'{what}' is not a resource.\n{}", resource_list()));
            }
            // Anything a stock can't hold is not an amount either.
            let amount: u32 = amount
                .parse()
                .map_err(|_| format!("'{amount}' is not an amount.\nUsage: {GIVE_USAGE}"))?;
            let mut bundle = ResourceBundle::ZERO;
            for resource in wanted {
                bundle.set(resource, amount);
            }
            Ok(ConsoleCommand::Give(bundle))
        }
        ["give", ..] => Err(format!("Usage: {GIVE_USAGE}")),
        _ => Err(format!(
            "Unknown command '{}'. Type help for the list.",
            words.first().copied().unwrap_or_default()
        )),
    }
}

/// What a grant came to, for the log: "500 food", or "500 of every
/// resource".
fn describe(bundle: &ResourceBundle) -> String {
    if *bundle == ResourceBundle::ZERO {
        return "nothing".to_owned();
    }
    if *bundle == ResourceBundle::splat(bundle.food) {
        return format!("{} of every resource", bundle.food);
    }
    let parts: Vec<String> = ResourceType::ALL
        .iter()
        .filter(|resource| bundle.get(**resource) > 0)
        .map(|resource| format!("{} {}", bundle.get(*resource), resource.word()))
        .collect();
    parts.join(", ")
}

/// Run a line the player entered: echo it, act on it, and say what happened.
fn submit(console: &mut DevConsole, session: &mut SimSession) {
    let line = console.input.trim().to_owned();
    console.input.clear();
    console.recalled = None;
    if line.is_empty() {
        return;
    }
    console.print(format!("> {line}"), palette::PARCHMENT_DIM);
    if console.history.last() != Some(&line) {
        console.history.push(line.clone());
    }
    match parse(&line) {
        Ok(ConsoleCommand::Give(resources)) => {
            // An amount of 0 is nothing to send.
            if resources != ResourceBundle::ZERO {
                session.enqueue(GameCommand::GrantResources { resources });
            }
            console.print(
                format!("Gave you {}.", describe(&resources)),
                palette::BONUS,
            );
        }
        Ok(ConsoleCommand::Help) => {
            for text in [
                format!("{GIVE_USAGE}: add to your stock"),
                resource_list(),
                "help: list the commands".to_owned(),
                "Up and Down recall commands. ~ or Esc closes.".to_owned(),
            ] {
                console.print(text, palette::PARCHMENT);
            }
        }
        Err(problem) => {
            for text in problem.lines() {
                console.print(text, palette::DANGER);
            }
        }
    }
}

/// `~` opens and closes the console, and Esc closes it. There is no console
/// in a multiplayer match.
///
/// Runs after the pause handler, which leaves an Esc that closes the console
/// alone.
pub fn toggle_console(
    keyboard: Res<ButtonInput<KeyCode>>,
    session: NonSend<SimSession>,
    mut console: ResMut<DevConsole>,
) {
    let open = open_after(
        console.open,
        keyboard.just_pressed(KeyCode::Backquote),
        keyboard.just_pressed(KeyCode::Escape),
        session.remote,
    );
    if open != console.open {
        console.open = open;
    }
}

/// Shut the console when the match is left or paused by anything but its
/// own keys (a button, the match ending), so it is not waiting open on the
/// way back in. Its log and history are kept.
pub fn close_console(mut console: ResMut<DevConsole>) {
    console.open = false;
}

/// Whether the console is open after this frame's keys: `~` (`toggle`) opens
/// and closes it, and Esc closes it. In a multiplayer match it is shut and
/// stays shut.
fn open_after(open: bool, toggle: bool, escape: bool, multiplayer: bool) -> bool {
    !multiplayer && !escape && (open != toggle)
}

/// Where the console goes: its bottom-left corner, and its width. It stands
/// above the bar's tab (the pause button and the clock), over the command
/// section, which keeps it clear of the minimap.
fn placement(layout: &BarLayout) -> (egui::Pos2, f32) {
    let commands = layout.commands;
    (
        egui::pos2(commands.left() + GAP, layout.tab.top() - GAP),
        (commands.width() - 2.0 * GAP).max(MIN_WIDTH),
    )
}

pub fn ui_console(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mut console: ResMut<DevConsole>,
    mut session: NonSendMut<SimSession>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let input_id = egui::Id::new("dev_console_input");
    if !console.open {
        // Give the keyboard back to the game.
        ctx.memory_mut(|memory| memory.surrender_focus(input_id));
        return;
    }
    // The key that opened the console doesn't also type into it.
    if keyboard.just_pressed(KeyCode::Backquote) {
        ctx.input_mut(|input| {
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Text(_)));
        });
    }
    let (enter, up, down) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Enter),
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::ArrowDown),
        )
    });

    let console = &mut *console;
    let (corner, width) = placement(&bar_layout(ctx.screen_rect(), &settings));
    egui::Area::new(egui::Id::new("dev_console"))
        .fixed_pos(corner)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                // Less the frame's margins and border.
                let width = width - 26.0;
                ui.set_width(width);
                for line in &console.log {
                    ui.label(
                        egui::RichText::new(&line.text)
                            .monospace()
                            .size(13.0)
                            .color(line.color),
                    );
                }
                if !console.log.is_empty() {
                    theme::paint_divider(ui, width);
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(">")
                            .monospace()
                            .size(13.0)
                            .color(palette::GOLD),
                    );
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut console.input)
                            .id(input_id)
                            .font(egui::FontId::monospace(13.0))
                            .text_color(palette::PARCHMENT)
                            .hint_text("type help for the commands")
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .lock_focus(true),
                    );
                    if enter {
                        submit(console, &mut session);
                    } else if up || down {
                        console.recall(if up { -1 } else { 1 });
                        // Leave the cursor after the recalled command.
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), input_id) {
                            let end = egui::text::CCursor::new(console.input.chars().count());
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(end)));
                            state.store(ui.ctx(), input_id);
                        }
                    }
                    // The console keeps the keyboard for as long as it is
                    // open, also after Enter or a click on the map.
                    if !field.has_focus() {
                        field.request_focus();
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_stands_above_the_bar_and_its_tab() {
        let settings = Settings::default();
        for size in [egui::vec2(1440.0, 900.0), egui::vec2(1024.0, 700.0)] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let layout = bar_layout(screen, &settings);
            let (corner, width) = placement(&layout);
            assert!(corner.y < layout.tab.top(), "{size:?}");
            assert!(corner.x > screen.left(), "{size:?}");
            assert!(corner.x + width < screen.right(), "{size:?}");
            assert!(width >= MIN_WIDTH, "{size:?}");
        }
    }

    #[test]
    fn give_names_a_resource_or_all_of_them() {
        assert_eq!(
            parse("give food 500"),
            Ok(ConsoleCommand::Give(ResourceBundle::new(500, 0, 0)))
        );
        assert_eq!(
            parse("  GIVE  Stone   75 "),
            Ok(ConsoleCommand::Give(ResourceBundle::new(0, 0, 75)))
        );
        assert_eq!(
            parse("give all 1000"),
            Ok(ConsoleCommand::Give(ResourceBundle::splat(1000)))
        );
        // Every resource can be given by name.
        for resource in ResourceType::ALL {
            let mut expected = ResourceBundle::ZERO;
            expected.set(resource, 1);
            let line = format!("give {} 1", resource.word());
            assert_eq!(parse(&line), Ok(ConsoleCommand::Give(expected)));
        }
    }

    #[test]
    fn a_grant_is_described_briefly() {
        let food = ResourceBundle::new(500, 0, 0);
        assert_eq!(describe(&food), "500 food");
        assert_eq!(describe(&food.with_gold(20)), "500 food, 20 gold");
        assert_eq!(describe(&ResourceBundle::splat(9)), "9 of every resource");
        assert_eq!(describe(&ResourceBundle::ZERO), "nothing");
    }

    #[test]
    fn mistakes_are_explained() {
        for line in [
            "give",
            "give food",
            "give food lots",
            "give food -5",
            "give food 500 wood",
            // More than a stock can hold.
            "give food 99999999999",
        ] {
            let problem = parse(line).expect_err(line);
            assert!(problem.contains(GIVE_USAGE), "{line}: {problem}");
        }
        // A name that is no resource gets the list of them.
        let resources = resource_list();
        assert_eq!(resources, "Resources: food, wood, stone, gold, knowledge");
        for line in ["give silver 500", "give silver 0", "give 500 food"] {
            let problem = parse(line).expect_err(line);
            assert!(problem.contains(&resources), "{line}: {problem}");
        }
        assert!(parse("silver 500").unwrap_err().contains("'silver'"));
        assert_eq!(parse("help"), Ok(ConsoleCommand::Help));
    }

    #[test]
    fn a_give_reaches_the_sim_as_a_stamped_command() {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let stock = |session: &SimSession| {
            let snapshot = session.runtime.as_ref().unwrap().get_snapshot().unwrap();
            let me = snapshot.players.iter().find(|p| p.id == session.player);
            me.unwrap().resources
        };
        let before = stock(&session);

        let mut console = DevConsole {
            input: "give wood 250".to_owned(),
            ..Default::default()
        };
        submit(&mut console, &mut session);
        // Nothing changes until the sim runs the command on its next tick.
        assert_eq!(stock(&session), before);
        session.runtime.as_mut().unwrap().step();
        assert_eq!(stock(&session), before + ResourceBundle::new(0, 250, 0));

        assert!(console.input.is_empty());
        let log: Vec<&str> = console.log.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(log, ["> give wood 250", "Gave you 250 wood."]);

        // An amount of 0 sends no command.
        let sent = session.next_sequence;
        console.input = "give all 0".to_owned();
        submit(&mut console, &mut session);
        assert_eq!(session.next_sequence, sent);
        assert_eq!(console.log.last().unwrap().text, "Gave you nothing.");
    }

    #[test]
    fn the_console_opens_only_in_single_player() {
        // `~` opens and closes it; with nothing pressed it stays as it is.
        assert!(open_after(false, true, false, false));
        assert!(!open_after(true, true, false, false));
        assert!(open_after(true, false, false, false));
        assert!(!open_after(false, false, false, false));
        // Esc closes it, and never opens it.
        assert!(!open_after(true, false, true, false));
        assert!(!open_after(false, false, true, false));

        // A multiplayer match: `~` does nothing, and a console left open
        // from an earlier match is shut.
        assert!(!open_after(false, true, false, true));
        assert!(!open_after(true, false, false, true));
    }

    #[test]
    fn a_bad_line_is_reported_and_sends_nothing() {
        let mut session = SimSession::default();
        let mut console = DevConsole {
            input: "give silver 5".to_owned(),
            ..Default::default()
        };
        submit(&mut console, &mut session);
        assert_eq!(session.next_sequence, 0);
        let log: Vec<&str> = console.log.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            log,
            [
                "> give silver 5",
                "'silver' is not a resource.",
                "Resources: food, wood, stone, gold, knowledge"
            ]
        );
        assert_eq!(console.log[1].color, palette::DANGER);

        // A blank line is ignored.
        console.input = "   ".to_owned();
        submit(&mut console, &mut session);
        assert_eq!(console.log.len(), 3);
        assert_eq!(console.history, ["give silver 5"]);
    }

    #[test]
    fn arrow_keys_recall_earlier_commands() {
        let mut session = SimSession::default();
        let mut console = DevConsole::default();
        for line in ["give food 1", "give wood 2", "give wood 2"] {
            console.input = line.to_owned();
            submit(&mut console, &mut session);
        }
        // The same command twice in a row is kept once.
        assert_eq!(console.history, ["give food 1", "give wood 2"]);

        console.recall(-1);
        assert_eq!(console.input, "give wood 2");
        console.recall(-1);
        assert_eq!(console.input, "give food 1");
        // The oldest is as far back as it goes.
        console.recall(-1);
        assert_eq!(console.input, "give food 1");
        console.recall(1);
        assert_eq!(console.input, "give wood 2");
        // Past the newest: an empty line again.
        console.recall(1);
        assert_eq!(console.input, "");
        console.recall(1);
        assert_eq!(console.input, "");
    }

    #[test]
    fn the_log_keeps_only_recent_lines() {
        let mut console = DevConsole::default();
        for n in 0..LOG_LINES + 3 {
            console.print(format!("line {n}"), palette::PARCHMENT);
        }
        assert_eq!(console.log.len(), LOG_LINES);
        assert_eq!(console.log[0].text, "line 3");
    }
}
