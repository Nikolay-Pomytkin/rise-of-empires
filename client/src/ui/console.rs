//! Developer console: a command line over the map, opened and closed with
//! the `~` key. Single-player only: it stays shut in a multiplayer match.
//!
//! A command that changes the match is sent to the sim as a stamped
//! [`GameCommand`], like any other order. The console never writes sim state
//! itself. One that changes only what this player is shown (`fog`) is done
//! here on the client, which is all the fog of war is.

mod feedback;

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use protocol::feedback::{validate_message, CameraView};
use shared::{AgeId, GameCommand, ResourceBundle, ResourceType};
use sim::AgeDef;

use super::hud_bar::bar_layout;
use super::theme::{self, palette};
use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::game_state::GameSetupData;
use crate::input::SelectionState;
use crate::keys::Action;
use crate::session::SimSession;
use crate::settings::Settings;

/// The console is as wide as the left panel below it, but no narrower than
/// this: wide enough for most lines not to wrap. It can extend above the
/// next panel.
const MIN_WIDTH: f32 = 420.0;
/// The log shows this many lines; older ones are dropped.
const LOG_LINES: usize = 9;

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
    feedback: Option<feedback::Delivery>,
    /// How many commands have changed a match so far, this run: a match
    /// whose count moves is marked in the player's history
    /// (`crate::history`).
    pub changes: u32,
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
    /// Go to this age (its id), with its Library research and the ages'
    /// before it.
    Age(String),
    /// The fog of war on (`Some(true)`) or off, or the other way from how
    /// it is (`None`).
    Fog(Option<bool>),
    Feedback(String),
    RetryFeedback,
    Help,
}

const GIVE_USAGE: &str = "give <resource|all> <amount>";
const AGE_USAGE: &str = "age <number|name>";
const FOG_USAGE: &str = "fog [on|off]";
const FEEDBACK_USAGE: &str = "feedback <sentence>";
const FEEDBACK_NOTICE: &str = "Sends your text, game version, match setup and state, camera, and selection to the developers. Leave out personal information.";

fn feedback_text(line: &str) -> Option<&str> {
    let line = line.trim();
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    line[..end]
        .eq_ignore_ascii_case("feedback")
        .then(|| line[end..].trim_start())
}

/// Every age by number and name, for the help and for a mistyped one:
/// "Ages: 1 ancient, 2 classical, …".
fn age_list(ages: &[AgeDef]) -> String {
    let mut ages: Vec<&AgeDef> = ages.iter().collect();
    ages.sort_by_key(|age| age.order);
    let names: Vec<String> = ages
        .iter()
        .map(|age| format!("{} {}", age.order, short_name(age)))
        .collect();
    format!("Ages: {}", names.join(", "))
}

/// An age's id without its `_age` ("industrial" for `industrial_age`).
fn short_name(age: &AgeDef) -> &str {
    age.id.strip_suffix("_age").unwrap_or(&age.id)
}

/// The age `words` name: its number, its id, its id without `_age`, or its
/// name ("industrial age"), in any case.
fn find_age<'a>(ages: &'a [AgeDef], words: &[&str]) -> Option<&'a AgeDef> {
    let joined = words.join("_");
    ages.iter().find(|age| {
        joined == age.order.to_string() || joined == age.id || joined == short_name(age)
    })
}

/// Every resource by name, for the help and for a mistyped one.
fn resource_list() -> String {
    let names: Vec<&str> = ResourceType::ALL.iter().map(|r| r.word()).collect();
    format!("Resources: {}", names.join(", "))
}

/// Read one line typed into the console, in a match with `ages`. The error
/// is what to tell the player, one log line per line of text.
fn parse(line: &str, ages: &[AgeDef]) -> Result<ConsoleCommand, String> {
    if let Some(message) = feedback_text(line) {
        validate_message(message).map_err(str::to_owned)?;
        return Ok(ConsoleCommand::Feedback(message.to_owned()));
    }
    let line = line.to_lowercase();
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["help"] => Ok(ConsoleCommand::Help),
        ["retry-feedback"] => Ok(ConsoleCommand::RetryFeedback),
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
        ["age"] => Err(format!("Usage: {AGE_USAGE}\n{}", age_list(ages))),
        ["age", name @ ..] => find_age(ages, name)
            .map(|age| ConsoleCommand::Age(age.id.clone()))
            .ok_or_else(|| format!("'{}' is not an age.\n{}", name.join(" "), age_list(ages))),
        ["fog"] => Ok(ConsoleCommand::Fog(None)),
        ["fog", "on"] => Ok(ConsoleCommand::Fog(Some(true))),
        ["fog", "off"] => Ok(ConsoleCommand::Fog(Some(false))),
        ["fog", ..] => Err(format!("Usage: {FOG_USAGE}")),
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

/// Take the fog of war off (`wanted` false) or put it back, or with `None`
/// whichever it isn't now, and say what the player is shown after. It is
/// the debug window's "Reveal map" ([`FogOfWar::reveal_all`]): only what
/// this player is shown, which the sim never hears of.
fn set_fog(fog: &mut FogOfWar, wanted: Option<bool>) -> &'static str {
    let reveal = wanted.map_or(!fog.reveal_all, |on| !on);
    fog.reveal_all = reveal;
    match (reveal, fog.reveals_map) {
        (true, _) => "Fog of war off: the whole map is shown.",
        (false, false) => "Fog of war on.",
        // A reveal of the match's own stays.
        (false, true) => "Fog of war on, but a wonder of yours still shows the whole map.",
    }
}

/// Run a line the player entered: echo it, act on it, and say what happened.
/// `fog` is the match's fog of war, if there is a map yet.
fn submit(
    console: &mut DevConsole,
    session: &mut SimSession,
    fog: Option<&mut FogOfWar>,
    view: Option<feedback::View<'_>>,
) {
    if session.remote || session.watching() {
        return;
    }
    let input = std::mem::take(&mut console.input);
    let line = input.trim();
    console.recalled = None;
    if line.is_empty() {
        return;
    }
    let is_feedback = feedback_text(line).is_some();
    if is_feedback {
        console.print("> feedback", palette::PARCHMENT_DIM);
    } else {
        console.print(format!("> {line}"), palette::PARCHMENT_DIM);
        if console
            .history
            .last()
            .is_none_or(|previous| previous != line)
        {
            console.history.push(line.to_owned());
        }
    }
    // The ages of the match, or of the game's own data before one starts.
    let ages = session.info.as_ref().map_or_else(
        || sim::GameData::embedded().tech_tree.ages,
        |info| info.tech_tree().ages.clone(),
    );
    match parse(line, &ages) {
        Ok(ConsoleCommand::Give(resources)) => {
            // An amount of 0 is nothing to send.
            if resources != ResourceBundle::ZERO {
                session.enqueue(GameCommand::GrantResources { resources });
                console.changes += 1;
            }
            console.print(
                format!("Gave you {}.", describe(&resources)),
                palette::BONUS,
            );
        }
        Ok(ConsoleCommand::Age(id)) => {
            let age = ages
                .iter()
                .find(|age| age.id == id)
                .expect("parsed from these");
            if session.runtime.as_ref().and_then(|r| r.encounter())
                .is_some_and(|battle| age.order > u32::from(battle.final_age)) {
                console.print("That age is beyond this campaign battle’s limit.".to_string(), palette::DANGER);
                return;
            }
            // The sim ignores an age already passed; say so here.
            let current = session.current.as_ref().and_then(|snapshot| {
                let me = snapshot.players.iter().find(|p| p.id == session.player)?;
                ages.iter().find(|a| a.id == me.current_age.0)
            });
            match current {
                Some(current) if current.order > age.order => console.print(
                    format!("You are past the {} already.", age.name),
                    palette::DANGER,
                ),
                _ => {
                    session.enqueue(GameCommand::ReachAge {
                        age: AgeId::new(&age.id),
                    });
                    console.changes += 1;
                    console.print(
                        format!(
                            "Took you to the {}, with its Library research and the ages' before it.",
                            age.name
                        ),
                        palette::BONUS,
                    );
                }
            }
        }
        Ok(ConsoleCommand::Fog(wanted)) => match fog {
            Some(fog) => {
                let said = set_fog(fog, wanted);
                // Seeing through the fog changes no sim, but the match.
                console.changes += 1;
                console.print(said, palette::BONUS);
            }
            None => console.print("There is no map to show yet.", palette::DANGER),
        },
        Ok(ConsoleCommand::Feedback(message)) => {
            let result = if console.feedback.as_ref().is_some_and(feedback::Delivery::sending) {
                Err("Feedback is already sending. Wait for the result.")
            } else {
                feedback::Delivery::new(message, view, session, fog.as_deref())
            };
            match result {
                Ok(mut delivery) => {
                    delivery.send();
                    console.feedback = Some(delivery);
                    console.print("Sending feedback and match details…", palette::PARCHMENT);
                }
                Err(problem) => {
                    console.input = input;
                    console.print(problem, palette::DANGER);
                }
            }
        }
        Ok(ConsoleCommand::RetryFeedback) => match console.feedback.as_mut() {
            Some(delivery) if !delivery.sending() => {
                delivery.send();
                console.print("Retrying feedback…", palette::PARCHMENT);
            }
            Some(_) => console.print("Feedback is already sending.", palette::PARCHMENT),
            None => console.print("There is no unsaved feedback to retry.", palette::PARCHMENT),
        },
        Ok(ConsoleCommand::Help) => {
            for text in [
                format!("{GIVE_USAGE}: add to your stock"),
                resource_list(),
                format!("{AGE_USAGE}: go to that age, with all Library research up to it"),
                age_list(&ages),
                format!("{FOG_USAGE}: show the whole map, or bring the fog of war back"),
                format!("{FEEDBACK_USAGE} sends text and match details privately. Use retry-feedback after an error."),
                "help: list the commands".to_owned(),
                "Up and Down recall commands. Esc closes.".to_owned(),
            ] {
                console.print(text, palette::PARCHMENT);
            }
        }
        Err(problem) => {
            if is_feedback {
                console.input = input;
            }
            for text in problem.lines() {
                console.print(text, palette::DANGER);
            }
        }
    }
}

/// Keep listening for the receipt while the console is closed or the match ends.
pub(super) fn poll_feedback(mut console: ResMut<DevConsole>) {
    let console = console.bypass_change_detection();
    match console.feedback.as_mut().and_then(feedback::Delivery::poll) {
        Some(Ok(id)) => {
            let message = format!("Feedback saved. Report ID {id}");
            console.feedback = None;
            console.print(message, palette::BONUS);
        }
        Some(Err(problem)) => console.print(
            format!("Could not confirm feedback. {problem} Type retry-feedback to resend."),
            palette::DANGER,
        ),
        None => {}
    }
}

/// `~` (unless the player changed it) opens and closes the console, and Esc
/// closes it. There is no console in a multiplayer match.
///
/// Runs after the pause handler, which leaves an Esc that closes the console
/// alone.
pub fn toggle_console(
    keyboard: Res<ButtonInput<KeyCode>>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    mut console: ResMut<DevConsole>,
) {
    let keys = &settings.keys;
    // A letter the player chose for it is typed into the open console.
    let typed = console.open && !keys.is_usual(Action::Console) && keys.types(Action::Console);
    let open = open_after(
        console.open,
        keys.just_pressed(Action::Console, &keyboard) && !typed,
        keyboard.just_pressed(KeyCode::Escape),
        // Nor over a replay, which takes no orders.
        session.remote || session.watching(),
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

pub fn ui_console(
    mut contexts: EguiContexts,
    mut was_open: Local<bool>,
    settings: Res<Settings>,
    mut console: ResMut<DevConsole>,
    mut session: NonSendMut<SimSession>,
    mut fog: Option<ResMut<FogOfWar>>,
    setup: Res<GameSetupData>,
    selection: Res<SelectionState>,
    camera: Query<(&Transform, &CameraState), With<MainCamera>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let input_id = egui::Id::new("dev_console_input");
    if !console.open {
        // Give the keyboard back to the game.
        ctx.memory_mut(|memory| memory.surrender_focus(input_id));
        *was_open = false;
        return;
    }
    // The key that opened the console doesn't also type into it.
    if !std::mem::replace(&mut *was_open, true) {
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
    // Above the left panel and as wide, clear of the
    // control group tabs on the bar's edge.
    let layout = bar_layout(ctx.viewport_rect(), &settings);
    let below = layout.left_panel();
    egui::Area::new(egui::Id::new("dev_console"))
        .fixed_pos(egui::pos2(below.left() + 8.0, layout.tabs.top() - 8.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                // Less the frame's margins and border.
                let width = below.width().max(MIN_WIDTH) - 26.0;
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
                if feedback_text(&console.input).is_some() {
                    ui.label(
                        egui::RichText::new(FEEDBACK_NOTICE)
                            .size(13.0)
                            .color(palette::PARCHMENT),
                    );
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
                            .frame(egui::Frame::NONE)
                            .lock_focus(true),
                    );
                    if enter {
                        let view = feedback::View {
                            setup: &setup,
                            selected: &selection.selected,
                            camera: camera.single().ok().map(|(transform, state)| CameraView {
                                grid: crate::iso::screen_to_grid(transform.translation.truncate())
                                    .to_array(),
                                zoom: state.zoom,
                            }),
                        };
                        submit(console, &mut session, fog.as_deref_mut(), Some(view));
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
    fn give_names_a_resource_or_all_of_them() {
        assert_eq!(
            parse("give food 500", &[]),
            Ok(ConsoleCommand::Give(ResourceBundle::new(500, 0, 0)))
        );
        assert_eq!(
            parse("  GIVE  Stone   75 ", &[]),
            Ok(ConsoleCommand::Give(ResourceBundle::new(0, 0, 75)))
        );
        assert_eq!(
            parse("give all 1000", &[]),
            Ok(ConsoleCommand::Give(ResourceBundle::splat(1000)))
        );
        // Every resource can be given by name.
        for resource in ResourceType::ALL {
            let mut expected = ResourceBundle::ZERO;
            expected.set(resource, 1);
            let line = format!("give {} 1", resource.word());
            assert_eq!(parse(&line, &[]), Ok(ConsoleCommand::Give(expected)));
        }
    }

    fn ages() -> Vec<AgeDef> {
        sim::GameData::embedded().tech_tree.ages
    }

    #[test]
    fn age_names_an_age_by_number_or_name() {
        let ages = ages();
        let industrial = Ok(ConsoleCommand::Age("industrial_age".to_owned()));
        for line in [
            "age 6",
            "age industrial",
            "AGE Industrial Age",
            "age industrial_age",
        ] {
            assert_eq!(parse(line, &ages), industrial, "{line}");
        }
        assert_eq!(
            parse("age 1", &ages),
            Ok(ConsoleCommand::Age("ancient_age".to_owned()))
        );
        let list = age_list(&ages);
        assert_eq!(
            list,
            "Ages: 1 ancient, 2 classical, 3 medieval, 4 gunpowder, 5 enlightenment, \
             6 industrial, 7 modern, 8 information"
        );
        for line in ["age", "age 0", "age 9", "age stone", "age industrial era"] {
            let problem = parse(line, &ages).expect_err(line);
            assert!(problem.contains(&list), "{line}: {problem}");
        }
        assert!(parse("age", &ages).unwrap_err().contains(AGE_USAGE));
    }

    #[test]
    fn an_age_reaches_the_sim_and_an_older_one_is_refused_here() {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let mine = |session: &SimSession| {
            let snapshot = session.runtime.as_ref().unwrap().get_snapshot().unwrap();
            let me = snapshot.players.iter().find(|p| p.id == session.player);
            me.unwrap().clone()
        };
        let mut console = DevConsole {
            input: "age medieval".to_owned(),
            ..Default::default()
        };
        submit(&mut console, &mut session, None, None);
        session.runtime.as_mut().unwrap().step();
        let me = mine(&session);
        assert_eq!(me.current_age, AgeId::new("medieval_age"));
        assert!(me.researched_techs.contains(&"science_3".to_owned()));
        assert_eq!(
            console.log.last().unwrap().text,
            "Took you to the Medieval Age, with its Library research and the ages' before it."
        );

        // Going back is refused before anything is sent.
        session.current = session.runtime.as_ref().unwrap().get_snapshot().cloned();
        let sent = session.next_sequence;
        console.input = "age 2".to_owned();
        submit(&mut console, &mut session, None, None);
        assert_eq!(session.next_sequence, sent);
        let last = console.log.last().unwrap();
        assert_eq!(last.text, "You are past the Classical Age already.");
        assert_eq!(last.color, palette::DANGER);
    }

    fn fog() -> FogOfWar {
        FogOfWar::new(8, Handle::default(), Handle::default())
    }

    #[test]
    fn fog_is_turned_off_and_on_or_the_other_way() {
        assert_eq!(parse("fog", &[]), Ok(ConsoleCommand::Fog(None)));
        assert_eq!(parse("fog on", &[]), Ok(ConsoleCommand::Fog(Some(true))));
        assert_eq!(
            parse(" FOG  Off ", &[]),
            Ok(ConsoleCommand::Fog(Some(false)))
        );
        for line in ["fog maybe", "fog on off", "fog 1"] {
            let problem = parse(line, &[]).expect_err(line);
            assert!(problem.contains(FOG_USAGE), "{line}: {problem}");
        }

        let mut fog = fog();
        // Off: the whole map is shown. Said again, nothing changes.
        assert!(set_fog(&mut fog, Some(false)).contains("off"));
        assert!(fog.reveal_all && fog.revealed());
        assert!(set_fog(&mut fog, Some(false)).contains("off"));
        assert!(fog.reveal_all);
        // On again, and by itself it goes the other way from how it is.
        assert_eq!(set_fog(&mut fog, Some(true)), "Fog of war on.");
        assert!(!fog.reveal_all && !fog.revealed());
        assert!(set_fog(&mut fog, None).contains("off"));
        assert!(fog.reveal_all);
        assert_eq!(set_fog(&mut fog, None), "Fog of war on.");
        assert!(!fog.reveal_all);
        // A wonder's reveal is the match's own: the console leaves it, and
        // says why the map is still shown.
        fog.reveals_map = true;
        assert!(set_fog(&mut fog, Some(true)).contains("wonder"));
        assert!(!fog.reveal_all && fog.reveals_map && fog.revealed());
    }

    #[test]
    fn fog_changes_what_is_shown_and_sends_the_sim_nothing() {
        let mut session = SimSession::default();
        let mut fog = fog();
        let mut console = DevConsole {
            input: "fog off".to_owned(),
            ..Default::default()
        };
        submit(&mut console, &mut session, Some(&mut fog), None);
        assert!(fog.reveal_all);
        assert_eq!(session.next_sequence, 0);
        let log: Vec<&str> = console.log.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            log,
            ["> fog off", "Fog of war off: the whole map is shown."]
        );
        assert_eq!(console.log[1].color, palette::BONUS);

        // With no map yet there is no fog to take off.
        console.input = "fog".to_owned();
        submit(&mut console, &mut session, None, None);
        let last = console.log.last().unwrap();
        assert_eq!(last.text, "There is no map to show yet.");
        assert_eq!(last.color, palette::DANGER);
    }

    #[test]
    fn help_lists_every_command_and_fits_the_log() {
        let mut session = SimSession::default();
        let mut console = DevConsole {
            input: "help".to_owned(),
            ..Default::default()
        };
        submit(&mut console, &mut session, None, None);
        // Nothing scrolled off: the line typed is still the first.
        assert_eq!(console.log[0].text, "> help");
        let log: Vec<&str> = console.log.iter().map(|line| line.text.as_str()).collect();
        for usage in [GIVE_USAGE, AGE_USAGE, FOG_USAGE, FEEDBACK_USAGE, "help"] {
            assert!(
                log.iter().skip(1).any(|line| line.starts_with(usage)),
                "{usage}: {log:?}"
            );
        }
    }

    #[test]
    fn feedback_preserves_free_text_and_rejects_empty_or_oversize_messages() {
        let message = "Move the Town Center  panel closer — merci!";
        assert_eq!(
            parse(&format!("  FeEdBaCk  {message}  "), &[]),
            Ok(ConsoleCommand::Feedback(message.to_owned()))
        );
        assert_eq!(
            parse("feedback Retry", &[]),
            Ok(ConsoleCommand::Feedback("Retry".to_owned()))
        );
        assert_eq!(
            parse("retry-feedback", &[]),
            Ok(ConsoleCommand::RetryFeedback)
        );
        assert!(parse("feedback   ", &[]).is_err());
        let at_limit = "é".repeat(protocol::feedback::MAX_MESSAGE_BYTES / 2);
        assert!(parse(&format!("feedback {at_limit}"), &[]).is_ok());
        assert!(parse(&format!("feedback {at_limit}!"), &[]).is_err());
        assert!(parse("feedback hello\nworld", &[]).is_err());
    }

    #[test]
    fn feedback_sends_without_changing_the_match_or_storing_text_in_console_history() {
        let mut session = SimSession::default();
        session.start_skirmish(20, 57, &shared::SkirmishSetup::default());
        let mut console = DevConsole {
            input: "feedback Add a rally marker".to_owned(),
            ..DevConsole::default()
        };
        let setup = GameSetupData::default();
        let view = || {
            Some(feedback::View {
                setup: &setup,
                selected: &[],
                camera: None,
            })
        };
        submit(&mut console, &mut session, None, view());
        assert!(console.feedback.as_ref().unwrap().sending());
        assert!(console
            .log
            .last()
            .unwrap()
            .text
            .starts_with("Sending feedback"));
        assert!(!console
            .log
            .iter()
            .any(|line| line.text.contains("rally marker")));
        assert!(console.history.is_empty());
        assert_eq!(console.changes, 0);
        assert_eq!(session.next_sequence, 0);

        console.input = "feedback A second idea".to_owned();
        submit(&mut console, &mut session, None, view());
        assert_eq!(console.input, "feedback A second idea");
        assert!(console.log.last().unwrap().text.contains("already sending"));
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
            let problem = parse(line, &[]).expect_err(line);
            assert!(problem.contains(GIVE_USAGE), "{line}: {problem}");
        }
        // A name that is no resource gets the list of them.
        let resources = resource_list();
        assert_eq!(
            resources,
            "Resources: food, wood, stone, gold, knowledge, oil"
        );
        for line in ["give silver 500", "give silver 0", "give 500 food"] {
            let problem = parse(line, &[]).expect_err(line);
            assert!(problem.contains(&resources), "{line}: {problem}");
        }
        assert!(parse("silver 500", &[]).unwrap_err().contains("'silver'"));
        assert_eq!(parse("help", &[]), Ok(ConsoleCommand::Help));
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
        submit(&mut console, &mut session, None, None);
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
        submit(&mut console, &mut session, None, None);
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
        submit(&mut console, &mut session, None, None);
        assert_eq!(session.next_sequence, 0);
        let log: Vec<&str> = console.log.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            log,
            [
                "> give silver 5",
                "'silver' is not a resource.",
                "Resources: food, wood, stone, gold, knowledge, oil"
            ]
        );
        assert_eq!(console.log[1].color, palette::DANGER);

        // A blank line is ignored.
        console.input = "   ".to_owned();
        submit(&mut console, &mut session, None, None);
        assert_eq!(console.log.len(), 3);
        assert_eq!(console.history, ["give silver 5"]);
    }

    #[test]
    fn arrow_keys_recall_earlier_commands() {
        let mut session = SimSession::default();
        let mut console = DevConsole::default();
        for line in ["give food 1", "give wood 2", "give wood 2"] {
            console.input = line.to_owned();
            submit(&mut console, &mut session, None, None);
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
