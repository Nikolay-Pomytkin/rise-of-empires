//! The tutorial borrows the match tips' two cards. The player advances the
//! painted cards, while the live card advances only from the match.
use std::borrow::Cow;

use bevy::prelude::{ButtonInput, KeyCode};
use bevy_egui::egui::{self, pos2, vec2, Rect, TextureId};
use shared::{ResourceBundle, ResourceType, UnitType};

use super::facts::Facts;
use super::steps::{Goal, PARTS, STEPS};
use super::Tutorial;
use crate::settings::Settings;
use crate::ui::{
    guide_card::{Card, Layout, Style},
    main_menu::Scene,
    play_menu::frame,
    theme::{self, palette},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Invitation,
    /// Opens a match that starts with this part.
    Welcome(usize),
    /// Ends this part, before the next.
    Finished(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Primary,
    Secondary,
}

/// What a painted card says.
struct Words {
    kicker: String,
    title: &'static str,
    lead: [&'static str; 3],
    detail: String,
}

/// How the later parts keep the player from waiting, said before each.
const GIFTS: &str =
    "In this part the tutorial gives you what you can't pay for. No other match does.";
const GIFTS_AHEAD: &str =
    "From then on the tutorial gives you what you can't pay for, which no other match does.";
const STOP: &str = "Or stop here: Tutorial on the main menu starts any part.";

impl Page {
    fn words(self) -> Words {
        let named = |part: usize| PARTS[part].name.to_uppercase();
        let count = |part: usize| PARTS[part].steps.len();
        match self {
            Self::Invitation => Words {
                kicker: "TUTORIAL".to_owned(),
                title: "New to Rise of Empires?",
                lead: ["Gather resources, ", "build a town", " and lead an army."],
                detail: "Practice against a peaceful rival at your own pace. You can return to the tutorial from the main menu.".to_owned(),
            },
            Self::Welcome(part) => {
                let (title, lead, detail) = match part {
                    0 => (
                        "Your first settlement",
                        ["Follow the ", "objective in the top right", " to build a town and win your first fight against a peaceful rival."],
                        "Look for a gold outline around the command you need. Each step advances as soon as you finish it.",
                    ),
                    1 => (
                        "From town to empire",
                        ["Your town is ready, with ", "citizens at work and three soldiers", ". Lead it into a new age, to a second city and to trade."],
                        GIFTS,
                    ),
                    _ => (
                        "Win the match",
                        ["Your empire is ready, with ", "two cities, scholars and a trade route", ". Raise a mixed army and take your rival's capital."],
                        GIFTS,
                    ),
                };
                Words {
                    kicker: format!("{}  ·  {} STEPS", named(part), count(part)),
                    title,
                    lead,
                    detail: detail.to_owned(),
                }
            }
            Self::Finished(part) => {
                let (title, lead, next) = match part {
                    0 => (
                        "Your town stands",
                        ["You built a town, raised an army and ", "won your first fight", ". Your soldiers march home."],
                        "Next, make it an empire, with research, a new age, a second city, scholars and trade, in about",
                    ),
                    _ => (
                        "Your empire grows",
                        ["You entered a new age, founded a second city and ", "opened a trade route", "."],
                        "Last, raise a mixed army and take your rival's capital, which wins the match, in about",
                    ),
                };
                let minutes = PARTS.get(part + 1).map_or(0, |next| next.minutes);
                // Only the first of the later parts has to say how it pays.
                let gifts = if part == 0 { format!("{GIFTS_AHEAD} ") } else { String::new() };
                Words {
                    kicker: format!("{}  ·  {} OF {} STEPS", named(part), count(part), count(part)),
                    title,
                    lead,
                    detail: format!("{next} {minutes} minutes. {gifts}{STOP}"),
                }
            }
        }
    }

    fn card(
        words: &Words,
        scene: Scene,
        sheet: Option<TextureId>,
        picture: Option<TextureId>,
    ) -> Card<'_> {
        Card {
            style: Style::Painted(scene),
            frame: sheet,
            picture,
            kicker: words.kicker.clone(),
            title: words.title,
            lead: words.lead.map(Cow::Borrowed),
            detail: Cow::Borrowed(&words.detail),
            note: None,
            body: 0.,
        }
    }

    pub(super) fn show(
        self,
        ctx: &egui::Context,
        scene: Scene,
        sheet: Option<TextureId>,
        picture: Option<TextureId>,
    ) -> Option<Choice> {
        let (primary, secondary) = match self {
            Self::Invitation => ("Play tutorial", "Not now"),
            Self::Welcome(_) => ("Begin", "Skip tutorial"),
            Self::Finished(_) => ("Continue", "Main menu"),
        };
        Self::card(&self.words(), scene, sheet, picture).show(
            ctx,
            "tutorial_card",
            0.,
            |ui, layout| {
                let r = footer(layout);
                let w = (r.width() - 12. * layout.scale) * 0.5;
                let right = Rect::from_min_size(pos2(r.right() - w, r.top()), vec2(w, r.height()));
                let left = Rect::from_min_size(r.min, right.size());
                let accept = frame::action_button(ui, right, primary, sheet, true, true);
                let other = frame::action_button(ui, left, secondary, sheet, false, true);
                // Honor keyboard activation on a focused secondary button before
                // falling back to the default Enter action.
                if accept {
                    Some(Choice::Primary)
                } else if other {
                    Some(Choice::Secondary)
                } else {
                    None
                }
            },
        )
    }

    pub(super) fn shortcut(self, keys: &ButtonInput<KeyCode>) -> Option<Choice> {
        if keys.just_pressed(KeyCode::Escape) {
            // Escape at the end of a part keeps the current match.
            Some(if matches!(self, Self::Finished(_)) {
                Choice::Primary
            } else {
                Choice::Secondary
            })
        } else if keys.just_pressed(KeyCode::Enter) {
            Some(Choice::Primary)
        } else {
            None
        }
    }
}

pub(super) fn footer(layout: &Layout) -> Rect {
    let r = layout.panel;
    Rect::from_center_size(
        r.center_bottom() - vec2(0., layout.footer * 0.5),
        vec2(
            r.width() - 2. * layout.inset,
            (44. * layout.scale).min(layout.footer * 0.57),
        ),
    )
}

/// "230 food and 20 wood", most plentiful kinds of the game first.
fn listed(bundle: &ResourceBundle) -> String {
    let mut parts: Vec<String> = ResourceType::ALL
        .into_iter()
        .filter(|&resource| bundle.get(resource) > 0)
        .map(|resource| format!("{} {}", bundle.get(resource), resource.word()))
        .collect();
    match (parts.pop(), parts.is_empty()) {
        (Some(last), false) => format!("{} and {last}", parts.join(", ")),
        (last, _) => last.unwrap_or_default(),
    }
}

/// How far along the step is, for the card's corner, from the same snapshot
/// that advances it.
fn count(goal: Goal, facts: &Facts) -> Option<String> {
    let of = |now: u32, needed: u32| Some(format!("{} / {needed}", now.min(needed)));
    let percent = |part: f32| Some(format!("{:.0}%", part.clamp(0., 1.) * 100.));
    match goal {
        Goal::Citizens(n) => of(facts.citizens, n),
        Goal::Soldiers(n) => of(facts.soldiers, n),
        Goal::Research => of(facts.tracks_ordered(), facts.tracks_needed),
        Goal::Scholars(n) => of(facts.units_of(UnitType::Scholar), n),
        Goal::Age(_) if facts.tracks_done() < facts.tracks_needed => {
            of(facts.tracks_done(), facts.tracks_needed)
        }
        Goal::Age(_) => percent(facts.advancing?),
        Goal::Army(army) => of(
            army.iter()
                .map(|(unit, n)| facts.units_of(*unit).min(*n))
                .sum(),
            army.iter().map(|(_, n)| n).sum(),
        ),
        // Of all there are: a few may lag behind.
        Goal::March(n) => of(facts.marched, facts.soldiers.max(n)),
        Goal::CapitalTaken => percent(facts.target()?.health),
        Goal::Victory => facts
            .rival_capital?
            .settles_in
            .map(|seconds| format!("{seconds} s")),
        Goal::SelectCitizens
        | Goal::Placed(_)
        | Goal::RivalFalls
        | Goal::Exploring
        | Goal::Cities(_)
        | Goal::Gold
        | Goal::Rare
        | Goal::TradeRoad
        | Goal::Rally => None,
    }
}

pub(super) fn objective(
    ctx: &egui::Context,
    tutorial: &Tutorial,
    settings: &Settings,
    sheet: Option<TextureId>,
    picture: Option<TextureId>,
) -> bool {
    let step = &STEPS[tutorial.step];
    let part = &PARTS[tutorial.part];
    let index = tutorial.step.saturating_sub(part.steps.start);
    let steps = part.steps.len();
    let detail = tutorial.trouble.map_or_else(
        || {
            step.text
                .replace("{rival}", tutorial.rival)
                .replace("{site}", tutorial.site)
        },
        |snag| snag.text(),
    );
    let given = listed(&tutorial.given);
    let note = format!("Given by the tutorial: {given}.");
    let card = Card {
        style: Style::Objective(settings),
        frame: sheet,
        picture,
        kicker: format!("{}  ·  {} OF {steps}", part.name.to_uppercase(), index + 1),
        title: step.title,
        lead: step.instruction.map(|part| settings.keys.fill(part)),
        detail: settings.keys.fill(&detail),
        note: (!given.is_empty()).then_some(note.as_str()),
        body: 0.,
    };
    let count = tutorial
        .seen
        .as_ref()
        .and_then(|(_, facts)| count(step.goal, facts));
    let reserve = if count.is_some() { 56. } else { 0. };
    card.show(ctx, "tutorial_goal", reserve, |ui, layout| {
        let p = ui.painter();
        let s = layout.scale;
        let r = footer(layout);
        if let Some(count) = count {
            let ink = palette::GOLD_BRIGHT;
            let font = egui::FontId::proportional(16. * s);
            let count = p.layout_no_wrap(count, font, ink);
            // Centered in its corner, unless it is too wide for that.
            let half = count.size() * 0.5;
            let x = (r.right() - 23. * s).min(r.right() - half.x);
            let y = layout.panel.top() + layout.header * 0.5;
            p.galley(pos2(x, y) - half, count, ink);
        }
        let skip = Rect::from_min_size(
            pos2(r.right() - 130. * s, r.top()),
            vec2(130. * s, r.height()),
        );
        // A segment for each step of the part.
        let pitch = (skip.left() - r.left() - 16. * s) / steps as f32;
        for i in 0..steps {
            let at = pos2(r.left() + (i as f32 + 0.5) * pitch, r.center().y);
            let bar = Rect::from_center_size(at, vec2(pitch - 4. * s, 3. * s));
            let ink = if i < index {
                palette::GOLD
            } else {
                palette::GOLD.gamma_multiply(0.25)
            };
            p.rect_filled(bar, 1., ink);
            if i == index {
                theme::paint_diamond(p, at, 5. * s, palette::GOLD_BRIGHT);
            }
        }
        frame::action_button(ui, skip, "Skip tutorial", sheet, false, true).then_some(())
    })
    .is_some()
}

/// How many words a player reads at the end of part `part`.
#[cfg(test)]
pub(super) fn reading(part: usize) -> f32 {
    let words = Page::Finished(part).words();
    let text = format!("{} {} {}", words.title, words.lead.concat(), words.detail);
    text.split_whitespace().count() as f32
}

#[cfg(test)]
mod tests;
