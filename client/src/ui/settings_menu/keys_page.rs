//! The keys, every action with its own: a click on one asks for the next key
//! pressed. A key that already does something else can be chosen all the
//! same, and both say so.

use super::*;
use crate::keys::{Action, Keys, Part};
use egui::{Align2, FontId, Painter, Stroke, StrokeKind, WidgetInfo, WidgetType};
use shared::EntityType;

const DANGER: Color32 = Color32::from_rgb(240, 128, 104);

/// Which action's key the page waits for, and why the last key pressed
/// won't do.
#[derive(Default)]
pub(super) struct Asking {
    pub about: Option<Action>,
    refused: Option<&'static str>,
}

impl Asking {
    /// The player pressed `key`: Esc leaves things as they are.
    pub fn answer(&mut self, keys: &mut Keys, key: KeyCode) {
        let Some(action) = self.about else {
            return;
        };
        self.refused = match key {
            KeyCode::Escape => None,
            key => keys.choose(action, key).err(),
        };
        if self.refused.is_none() {
            self.about = None;
        }
    }
}

/// Keep this frame's keys from doing anything on the page.
pub(super) fn swallow(ctx: &egui::Context) {
    ctx.input_mut(|input| {
        let key = |event: &egui::Event| {
            matches!(
                event,
                egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Ime(_)
            )
        };
        input.events.retain(|event| !key(event));
    });
    ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
}

fn title(part: Part) -> &'static str {
    match part {
        Part::Camera => "CAMERA",
        Part::Units => "WITH UNITS SELECTED",
        Part::Training => "TRAINING, WITH ITS BUILDING SELECTED",
        Part::Interface => "INTERFACE",
    }
}

/// An action's name, and what there is to say about it.
fn words(action: Action) -> (&'static str, &'static str) {
    match action {
        Action::PanUp => ("Move up", "The arrow keys always work too."),
        Action::PanDown => ("Move down", ""),
        Action::PanLeft => ("Move left", ""),
        Action::PanRight => ("Move right", ""),
        Action::AttackMove => ("Attack-move", ""),
        Action::Patrol => ("Patrol", ""),
        Action::Stop => ("Stop", ""),
        Action::Explore => ("Explore", "Scouts."),
        Action::Raid => ("Raid", "Airfields."),
        Action::Cover => ("Cover", "Airfields."),
        Action::Delete => ("Delete units", ""),
        Action::ShowOrders => ("Show where they are going", "While you hold it."),
        Action::Train(unit) => (crate::ui::kind_label(EntityType::Unit(unit)), ""),
        Action::Goals => ("Goals", ""),
        Action::Chat => ("Chat", "In multiplayer."),
        Action::Console => ("Developer console", "In single-player."),
        Action::Debug => ("Debug readout", ""),
    }
}

/// "Stop", "Stop and Patrol", "Stop, Patrol and Goals".
fn listed(actions: &[Action]) -> String {
    let names: Vec<&str> = actions.iter().map(|&action| words(action).0).collect();
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// A key cap, for the page's icon.
pub(super) fn paint_key(p: &Painter, rect: Rect, ink: Color32) {
    let cap = rect.shrink(rect.width() * 0.08);
    let pen = Stroke::new((rect.width() * 0.07).max(1.), ink);
    p.rect_stroke(cap, rect.width() * 0.16, pen, StrokeKind::Inside);
    let foot = cap.bottom() - cap.height() * 0.2;
    let side = cap.width() * 0.2;
    p.hline(cap.left() + side..=cap.right() - side, foot, pen);
    p.text(
        cap.center() - vec2(0., cap.height() * 0.1),
        Align2::CENTER_CENTER,
        "A",
        FontId::proportional(rect.height() * 0.5),
        ink,
    );
}

impl Rows<'_> {
    pub fn keys(&mut self, keys: &mut Keys, asking: &mut Asking) {
        self.intro(keys);
        for part in Part::ALL {
            self.section(title(part));
            for action in Action::all().filter(|action| action.part() == part) {
                self.key(action, keys, asking);
            }
        }
        let end = 12. * self.scale;
        self.ui.add_space(end);
    }

    /// How it works, and every key back to the game's own.
    fn intro(&mut self, keys: &mut Keys) {
        let s = self.scale;
        self.ui.add_space(10. * s);
        let r = self.row_in(
            CAPTION,
            "Click a key to change it",
            "Esc, Shift, Ctrl, the arrows and the numbers stay as they are.",
            150.,
            36.,
        );
        let changed = !keys.all_usual();
        if self.plate(r, "Reset keys", 0, changed, false) {
            keys.reset_all();
        }
    }

    fn key(&mut self, action: Action, keys: &mut Keys, asking: &mut Asking) {
        let s = self.scale;
        let (name, about) = words(action);
        let asked = asking.about == Some(action);
        let clashes = keys.clashes(action);
        let (hint, ink) = if asked {
            match asking.refused {
                Some(why) => (format!("{why}."), DANGER),
                None => ("Esc leaves it as it is.".to_owned(), PALE),
            }
        } else if !clashes.is_empty() {
            (format!("Same key as {}.", listed(&clashes)), DANGER)
        } else if action.part() == Part::Units && keys.pans(action) {
            ("Held down, it also moves the camera.".to_owned(), CAPTION)
        } else {
            (about.to_owned(), CAPTION)
        };
        let r = self.row_in(ink, name, &hint, 190., 36.);
        let mut cap = r;
        cap.min.x = r.right() - 144. * s;
        let label = match keys.name(action) {
            _ if asked => "Press a key",
            "" => "None",
            name => name,
        }
        .to_owned();
        if self.plate(cap, &label, action_index(action), true, asked) {
            asking.about = (!asked).then_some(action);
            asking.refused = None;
        }
        if keys.is_usual(action) || asked {
            return;
        }
        // Back to the game's own key.
        let undo = Rect::from_center_size(
            pos2(cap.left() - 24. * s, cap.center().y),
            egui::Vec2::splat(34. * s),
        );
        let label = format!("Back to {}", keys.usual_name(action));
        let response = self.button(undo, "undo", action_index(action));
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        let hot = response.hovered() || response.has_focus();
        self.art_undo(undo, if hot { PALE } else { GOLD });
        if response.on_hover_text(label).clicked() {
            keys.reset(action);
        }
    }

    /// A button with a word on it. Whether it was clicked.
    fn plate(&self, r: Rect, label: &str, index: usize, enabled: bool, lit: bool) -> bool {
        let s = self.scale;
        let response = if enabled {
            self.button(r, "plate", index)
        } else {
            let id = self.ui.id().with(("plate", index));
            self.ui.interact(r, id, egui::Sense::hover())
        };
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
        let hot = enabled && (response.hovered() || response.has_focus());
        let ink = if enabled {
            PALE
        } else {
            PALE.gamma_multiply(0.4)
        };
        let fill = if lit || hot {
            Color32::from_rgb(77, 63, 43)
        } else {
            theme::palette::BUTTON
        };
        let edge = if lit { PALE } else { GOLD.gamma_multiply(0.5) };
        let p = self.ui.painter();
        p.rect(r, 3., fill, Stroke::new(1., edge), StrokeKind::Inside);
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(16. * s),
            ink,
        );
        enabled && response.clicked()
    }

    /// An arrow bent back on itself.
    fn art_undo(&self, r: Rect, ink: Color32) {
        let s = self.scale;
        let c = r.center();
        let p = self.ui.painter();
        let turn = |i: i32| {
            let angle = (-140. + 270. * i as f32 / 14.).to_radians();
            c + vec2(angle.cos(), angle.sin()) * 7.5 * s
        };
        let pen = Stroke::new(1.6 * s, ink);
        p.add(egui::Shape::line((0..=14).map(turn).collect(), pen));
        let tip = turn(0);
        let head = vec![
            tip + vec2(-4., -1.5) * s,
            tip + vec2(4.5, -3.) * s,
            tip + vec2(1.5, 5.) * s,
        ];
        p.add(egui::Shape::convex_polygon(head, ink, Stroke::NONE));
    }
}

/// Tells the rows' buttons apart, the first being the page's own.
fn action_index(action: Action) -> usize {
    1 + Action::all().position(|other| other == action).unwrap_or(0)
}
