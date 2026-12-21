//! The tutorial borrows the match tips' two cards. The player advances the
//! painted cards, while the live card advances only from the match.
use bevy::prelude::{ButtonInput, KeyCode};
use bevy_egui::egui::{self, pos2, vec2, Rect, TextureId};

use super::{Goal, Tutorial, STEPS};
use crate::settings::Settings;
use crate::ui::{
    guide_card::{Card, Layout, Style},
    main_menu::Scene,
    play_menu::frame,
    theme::{self, palette},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Invitation,
    Welcome,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Primary,
    Secondary,
}

impl Page {
    fn card(
        self,
        scene: Scene,
        sheet: Option<TextureId>,
        picture: Option<TextureId>,
    ) -> Card<'static> {
        let (kicker, title, lead, detail) = match self {
            Self::Invitation => (
                "TUTORIAL".to_owned(),
                "New to Rise of Empires?",
                ["Gather resources, ", "build a town", " and lead an army."],
                "Practice against a peaceful rival at your own pace. You can return to the tutorial from the main menu.",
            ),
            Self::Welcome => (
                format!("TUTORIAL  ·  {} STEPS", STEPS.len()),
                "Your first settlement",
                ["Follow the ", "objective in the top right", " to build a town and win your first fight against a peaceful rival."],
                "Look for a gold outline around the command you need. Each step advances as soon as you finish it.",
            ),
            Self::Finished => (
                format!("{} OF {} STEPS", STEPS.len(), STEPS.len()),
                "Tutorial complete",
                ["You built a town, raised an army and ", "won your first fight", "."],
                "Keep playing to build a library and research the next age, or start a new match from the main menu.",
            ),
        };
        Card {
            style: Style::Painted(scene),
            frame: sheet,
            picture,
            kicker,
            title,
            lead,
            detail,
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
            Self::Welcome => ("Begin", "Skip tutorial"),
            Self::Finished => ("Keep playing", "Main menu"),
        };
        self.card(scene, sheet, picture)
            .show(ctx, "tutorial_card", 0., |ui, layout| {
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
            })
    }

    pub(super) fn shortcut(self, keys: &ButtonInput<KeyCode>) -> Option<Choice> {
        if keys.just_pressed(KeyCode::Escape) {
            // Escape at the end keeps the current match.
            Some(if self == Self::Finished {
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

fn footer(layout: &Layout) -> Rect {
    let r = layout.panel;
    Rect::from_center_size(
        r.center_bottom() - vec2(0., layout.footer * 0.5),
        vec2(
            r.width() - 2. * layout.inset,
            (44. * layout.scale).min(layout.footer * 0.57),
        ),
    )
}

pub(super) fn objective(
    ctx: &egui::Context,
    tutorial: &Tutorial,
    settings: &Settings,
    sheet: Option<TextureId>,
    picture: Option<TextureId>,
) -> bool {
    let index = tutorial.step;
    let step = &STEPS[index];
    let detail = step.text.replace("{rival}", tutorial.rival);
    let card = Card {
        style: Style::Objective(settings),
        frame: sheet,
        picture,
        kicker: format!("TUTORIAL  ·  {} OF {}", index + 1, STEPS.len()),
        title: step.title,
        lead: step.instruction,
        detail: &detail,
    };
    // Counts come from the same snapshot that advances the objective.
    let count = tutorial
        .seen
        .as_ref()
        .and_then(|(_, facts)| match step.goal {
            Goal::Citizens(n) => Some((facts.citizens, n)),
            Goal::Soldiers(n) => Some((facts.soldiers, n)),
            _ => None,
        });
    let reserve = if count.is_some() { 56. } else { 0. };
    card.show(ctx, "tutorial_goal", reserve, |ui, layout| {
        let p = ui.painter();
        let s = layout.scale;
        let r = footer(layout);
        if let Some((current, needed)) = count {
            let x = r.right() - 23. * s;
            let y = layout.panel.top() + layout.header * 0.5;
            p.text(
                pos2(x, y),
                egui::Align2::CENTER_CENTER,
                format!("{current} / {needed}"),
                egui::FontId::proportional(16. * s),
                palette::GOLD_BRIGHT,
            );
        }
        let skip = Rect::from_min_size(
            pos2(r.right() - 130. * s, r.top()),
            vec2(130. * s, r.height()),
        );
        let pitch = (skip.left() - r.left() - 16. * s) / STEPS.len() as f32;
        for i in 0..STEPS.len() {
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

#[cfg(test)]
mod tests;
