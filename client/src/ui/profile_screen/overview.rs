//! Crown profile. Keep navigation outside the list's scroll area. The same
//! account summary and record move to a tab when the window narrows.

use super::*;
use crate::ui::{
    idle_buttons,
    play_menu::{
        frame::{action_button, heading, title},
        segments, GOLD, LINE, MUTED, PALE, TEXT,
    },
};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, TextureId, Ui};

const WIDTH: f32 = 1136.;
const HEIGHT: f32 = 736.;
const RAIL: f32 = 300.;
const ROW: f32 = 70.;

struct Layout {
    frame: Rect,
    body: Rect,
    scale: f32,
    slim: bool,
}

impl Layout {
    fn new(view: Rect) -> Self {
        let room = (view.size() - vec2(24., 30.)).max(vec2(1., 1.));
        let slim = room.x < WIDTH * 0.82;
        let scale = (room.y / HEIGHT)
            .clamp(0.84, 1.)
            .min(room.x / if slim { 390. } else { WIDTH })
            .min(room.y / 398.);
        let size = room.min(vec2(if slim { 820. } else { WIDTH }, HEIGHT) * scale);
        let frame = Rect::from_center_size(view.center(), size);
        let mut body = frame.shrink(3. * scale);
        body.min.y += 95. * scale;
        body.max.y -= 67. * scale;
        Self {
            frame,
            body,
            scale,
            slim,
        }
    }
}

/// Reuse the menu's current painting and frame. Only ask Bevy for portraits
/// of rows inside the clip, even if this page has twenty different rulers.
pub(super) fn draw(
    ctx: &egui::Context,
    screen: &ProfileScreen,
    account: &Account,
    names: &Names,
    texture: Option<TextureId>,
    mut portrait: impl FnMut(&str) -> Option<TextureId>,
) -> Back {
    let view = ctx.content_rect();
    let layout = Layout::new(view);
    let Layout {
        frame,
        mut body,
        scale: s,
        slim,
    } = layout;
    let id = egui::Id::new("profile_screen");
    egui::Modal::new(id)
        .area(
            egui::Modal::default_area(id)
                .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                .constrain(false)
                .fade_in(false),
        )
        .frame(egui::Frame::NONE)
        .backdrop_color(Color32::from_black_alpha(83))
        .show(ctx, |ui| {
            ui.set_min_size(view.size());
            let details = screen.opened.is_some();
            theme::crown_window(
                ui,
                frame,
                s,
                texture,
                if details { "Match results" } else { "Profile" },
            );
            let p = ui.painter().clone();
            let rule = Stroke::new(1., LINE);
            p.hline(body.x_range(), body.top(), rule);
            if details {
                let r = Rect::from_min_max(
                    body.min + vec2(24., 17.) * s,
                    frame.max - vec2(24., 22.) * s,
                );
                let mut child = ui.new_child(egui::UiBuilder::new().id_salt("results").max_rect(r));
                child.set_clip_rect(r.expand(5.));
                child.spacing_mut().item_spacing.y = 8.;
                return entry_view(&mut child, screen, names, texture);
            }
            let mut back = Back::Stay;
            let foot = Rect::from_min_max(body.left_bottom(), frame.max);
            p.hline(body.x_range(), body.bottom(), rule);
            let mut tab = screen.tab;
            if slim {
                let tabs = Rect::from_center_size(
                    body.center_top() + vec2(0., 29.) * s,
                    vec2((body.width() - 36. * s).min(444. * s), 36. * s),
                );
                segments(
                    ui,
                    tabs,
                    &[
                        (Tab::Matches, "Match history", "Browse matches and results"),
                        (
                            Tab::Account,
                            "Stats & account",
                            "View your record or manage your account",
                        ),
                    ],
                    &mut tab,
                    true,
                );
                if tab != screen.tab {
                    back = Back::Tab(tab);
                }
                body.min.y += 57. * s;
            }
            let page = match &screen.list {
                Fetch::Got(page) => Some(page),
                _ => None,
            };
            if !slim || tab == Tab::Account {
                let mut side = body;
                if !slim {
                    side.max.x = side.left() + RAIL * s;
                    body.min.x = side.right();
                    p.rect_filled(side, 0., Color32::from_black_alpha(40));
                    p.vline(side.right(), side.y_range(), rule);
                }
                let action = record(ui, side, s, account, page, names);
                if !matches!(action, Back::Stay) {
                    back = action;
                }
            }
            if !slim || tab == Tab::Matches {
                let action = history(ui, body, &layout, screen, account, names, &mut portrait);
                if !matches!(action, Back::Stay) {
                    back = action;
                }
                if let Some(page) = page {
                    if let Some(offset) = pagination(ui, foot, s, screen.offset, page) {
                        back = Back::Page(offset);
                    }
                }
            }
            let home = Rect::from_center_size(
                foot.left_center() + vec2(95., -1.) * s,
                vec2(148., 37.) * s,
            );
            if action_button(ui, home, "Main menu", texture, false, true) {
                back = Back::ToMenu;
            }
            back
        })
        .inner
}

fn scroll(ui: &mut Ui, rect: Rect, id: impl egui::AsIdSalt, contents: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    child.set_clip_rect(rect);
    child.spacing_mut().scroll.dormant_handle_opacity = 0.76;
    child.spacing_mut().item_spacing.y = 0.;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .min_scrolled_height(0.)
        .show(&mut child, contents);
}

fn record(
    ui: &mut Ui,
    side: Rect,
    s: f32,
    account: &Account,
    page: Option<&HistoryPage>,
    names: &Names,
) -> Back {
    let mut action = Back::Stay;
    // Fit both sets of statistics in a short sidebar before resorting to scrolling.
    let step = ((side.height() / s - 148.) / 2.).clamp(166., 199.);
    scroll(ui, side, "record", |ui| {
        let width = (ui.available_width() - 44. * s).min(350. * s);
        let origin = ui.cursor().min + vec2((ui.available_width() - width) / 2., 0.);
        let at = |y: f32, h: f32| Rect::from_min_size(origin + vec2(0., y * s), vec2(width, h * s));
        let p = ui.painter();
        heading(ui, at(13., 36.), "Account", s, true);
        let identity = who(account);
        let email = at(51., 25.);
        let g = theme::wrapped_galley(ui, &identity, FontId::proportional(17. * s), TEXT, width, 1);
        p.galley(email.center() - g.size() / 2., g, TEXT);
        ui.interact(email, ui.id().with("identity"), Sense::hover())
            .on_hover_text(format!("{identity}\n{}", kept_to(account)));
        let mut manage = at(90., 36.);
        if account.suggest_sign_in() {
            let mut login = manage;
            login.max.x = manage.center().x - 4. * s;
            manage.min.x = manage.center().x + 4. * s;
            if action_button(ui, login, "Sign in", None, true, true) {
                action = Back::SignIn;
            }
        }
        let label = if account.suggest_sign_in() {
            "Manage"
        } else {
            "Manage account"
        };
        if action_button(ui, manage, label, None, false, true) {
            action = Back::Account;
        }
        if let Some(page) = page {
            totals(
                ui,
                at(148., step),
                s,
                Kind::Multiplayer,
                &page.summary.multiplayer,
                names,
            );
            totals(
                ui,
                at(148. + step, step),
                s,
                Kind::Single,
                &page.summary.single,
                names,
            );
            ui.set_min_height((148. + 2. * step) * s);
        } else {
            ui.set_min_height(140. * s);
        }
    });
    action
}

fn totals(ui: &Ui, r: Rect, s: f32, kind: Kind, totals: &Totals, names: &Names) {
    let p = ui.painter();
    let head = Rect::from_min_size(r.min, vec2(r.width(), 42. * s));
    p.hline(head.x_range(), head.top(), Stroke::new(1., LINE));
    let icon = head.left_center() + vec2(10., 7.) * s;
    match kind {
        Kind::Multiplayer => idle_buttons::paint_swords(p, icon, 9. * s, GOLD),
        Kind::Single => theme::paint_city_glyph(p, icon, GOLD),
    }
    title(
        ui,
        head.translate(vec2(30., 7.) * s),
        mode(kind),
        18. * s,
        PALE,
        false,
    );
    let empire = totals
        .empire
        .as_deref()
        .map_or_else(|| "–".into(), |id| names.empire(id));
    for (i, (label, value)) in [
        ("Matches", totals.matches.to_string()),
        ("Wins", totals.wins.to_string()),
        ("Time played", duration(totals.seconds)),
        ("Most played", empire),
    ]
    .iter()
    .enumerate()
    {
        let center = r.left_top() + vec2(0., 64. * s + i as f32 * (r.height() - 65. * s) / 4.);
        let label = p.text(
            center,
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.5 * s),
            MUTED,
        );
        let g = theme::wrapped_galley(
            ui,
            value,
            FontId::proportional(16. * s),
            TEXT,
            r.right() - label.right() - 6. * s,
            1,
        );
        let pos = pos2(r.right() - g.size().x, center.y - g.size().y / 2.);
        if g.elided {
            ui.interact(
                Rect::from_min_size(pos, g.size()),
                ui.id().with((kind, i)),
                Sense::hover(),
            )
            .on_hover_text(value);
        }
        p.galley(pos, g, TEXT);
    }
}

pub(super) fn mode(kind: Kind) -> &'static str {
    match kind {
        Kind::Multiplayer => "Multiplayer",
        Kind::Single => "Single-player",
    }
}

fn pagination(ui: &Ui, foot: Rect, s: f32, offset: usize, page: &HistoryPage) -> Option<usize> {
    let n = page.entries.len();
    let paged = offset > 0 || page.more;
    let right = foot.right_center() - vec2(22., 1.) * s;
    if paged {
        let next = Rect::from_center_size(right - vec2(45., 0.) * s, vec2(90., 36.) * s);
        let prev = next.translate(vec2(-99., 0.) * s);
        if action_button(ui, prev, "Newer", None, false, offset > 0) {
            return Some(offset.saturating_sub(protocol::history::PAGE_ENTRIES));
        }
        if action_button(ui, next, "Older", None, false, page.more && n > 0) {
            return Some(offset + n);
        }
    }
    if n > 0 && (!paged || foot.width() >= 540. * s) {
        let (text, gap) = if paged {
            (format!("{}–{}", offset + 1, offset + n), 210.)
        } else {
            (count(n as u32, "match", "matches"), 0.)
        };
        ui.painter().text(
            right - vec2(gap, 0.) * s,
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(15. * s),
            MUTED,
        );
    }
    None
}

fn history(
    ui: &mut Ui,
    mut area: Rect,
    layout: &Layout,
    screen: &ProfileScreen,
    account: &Account,
    names: &Names,
    portrait: &mut impl FnMut(&str) -> Option<TextureId>,
) -> Back {
    let s = layout.scale;
    area = area.shrink2(vec2(20., 0.) * s);
    let mut back = Back::Stay;
    let header = Rect::from_min_size(area.min, vec2(area.width(), 66. * s));
    // Only the full layout needs a heading. On narrow screens the tab
    // above the filters already names the list.
    let show_heading = !layout.slim;
    let controls = if show_heading {
        let mut controls = header;
        controls.min.x = controls.right() - 399. * s;
        let mut label = header;
        label.max.x = controls.left() - 18. * s;
        heading(ui, label, "Match history", s, false);
        controls
    } else {
        header
    };
    let mut filter = screen.filter;
    segments(
        ui,
        controls.shrink2(vec2(0., 15.) * s),
        &[
            (None, "All matches", "Show all matches"),
            (
                Some(Kind::Multiplayer),
                "Multiplayer",
                "Show multiplayer matches",
            ),
            (
                Some(Kind::Single),
                "Single-player",
                "Show single-player matches",
            ),
        ],
        &mut filter,
        true,
    );
    if filter != screen.filter {
        return Back::Filter(filter);
    }
    area.min.y = header.bottom();
    area.max.y -= 10. * s;
    scroll(ui, area, ("history", screen.filter, screen.offset), |ui| {
        let (note, retry) = match (&account.standing, &screen.list) {
            (Standing::Off, _) => ("The server isn't keeping match histories right now.", true),
            (_, Fetch::Failed { status: 0, .. }) => (UNREACHABLE, true),
            (_, Fetch::Failed { why, .. }) => (why.as_str(), true),
            (_, Fetch::Idle | Fetch::Asking(_)) => ("Loading match history…", false),
            (_, Fetch::Got(page)) if page.entries.is_empty() => (empty_message(screen), false),
            (_, Fetch::Got(page)) => {
                let now = crate::save_load::now_seconds();
                for entry in &page.entries {
                    if entry_row(ui, entry, names, portrait, now, s) {
                        back = Back::Open(entry.id);
                    }
                }
                return;
            }
        };
        ui.add_space((area.height() * 0.25).min(94. * s));
        ui.vertical_centered(|ui| {
            ui.set_max_width(ui.available_width().min(407. * s));
            theme::paint_compass_rose(
                ui.painter(),
                ui.cursor().center_top() + vec2(0., 24.) * s,
                22. * s,
                0.,
            );
            ui.add_space(64. * s);
            say(ui, note, MUTED);
            if retry {
                ui.add_space(16. * s);
                if crate::ui::play_menu::frame::flow_button(ui, "Try again", BUTTON, false, true)
                    .clicked()
                {
                    back = Back::Retry;
                }
            }
        });
    });
    back
}

fn empty_message(screen: &ProfileScreen) -> &'static str {
    match (screen.offset, screen.filter) {
        (1.., _) => "No older matches.",
        (_, Some(Kind::Multiplayer)) => "No multiplayer matches yet.",
        (_, Some(Kind::Single)) => "No single-player matches yet.",
        _ => {
            "No matches yet. Multiplayer games appear here automatically. Single-player \
              games appear after two minutes or when you win or lose."
        }
    }
}

fn entry_row(
    ui: &mut Ui,
    entry: &Entry,
    names: &Names,
    portrait: &mut impl FnMut(&str) -> Option<TextureId>,
    now: u64,
    s: f32,
) -> bool {
    let compact = ui.available_width() < 710. * s;
    let size = vec2(ui.available_width(), if compact { 108. } else { ROW } * s);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let texture = if entry.leader.is_empty() {
        None
    } else {
        portrait(&entry.leader)
    };
    let p = ui.painter_at(rect);
    let hot = response.hovered() || response.has_focus();
    let ruler = names.ruled(&entry.empire, &entry.leader);
    let empire = if entry.empire.is_empty() {
        "No empire".to_owned()
    } else {
        names.empire(&entry.empire)
    };
    let leader = names.leader(&entry.leader);
    let opponents = entry
        .rivals
        .iter()
        .map(|rival| {
            if rival.human {
                rival.name.clone()
            } else {
                format!("{} (AI)", names.empire(&rival.empire))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let versus = if opponents.is_empty() {
        String::new()
    } else {
        format!("vs. {opponents}")
    };
    let map = setting(entry);
    let clock = graphs::clock(entry.seconds);
    let kind = mode(entry.kind);
    let (result, color) = outcome_words(entry.outcome, entry.resigned, entry.ending);
    let date = when(entry.started_at, now);
    let label = format!("{ruler}\n{map}\n{kind} · {clock} · {result} · {date}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    p.rect_filled(
        rect.shrink2(vec2(0., 2.) * s),
        3.,
        if hot {
            palette::BUTTON_HOVER
        } else {
            Color32::from_black_alpha(52)
        },
    );
    let y = if compact {
        rect.center().y - 22.5 * s
    } else {
        rect.center().y
    };
    let center = pos2(rect.left() + 35. * s, rect.center().y);
    theme::paint_medallion(&p, center, 20. * s, texture, hot);
    let mut cut = false;
    let mut line = |x: f32, dy: f32, width: f32, words: &str, size: f32, ink: Color32| {
        let g = theme::wrapped_galley(ui, words, FontId::proportional(size * s), ink, width, 1);
        cut |= g.elided;
        p.galley(pos2(x, y + dy * s - g.size().y / 2.), g, ink);
    };
    // Reserve the result, date and disclosure arrow before fitting variable text.
    let first = rect.left() + 72. * s;
    let status = rect.right() - 136. * s;
    let map_x = if compact {
        first
    } else {
        first + (status - first) * 0.335
    };
    let empire_end = if compact { status } else { map_x };
    line(
        first,
        -11.,
        empire_end - first - 8. * s,
        &empire,
        17.5,
        TEXT,
    );
    line(first, 11., empire_end - first - 8. * s, &leader, 15., MUTED);
    let settings_end = if compact { status } else { status - 117. * s };
    let width = settings_end - map_x - 8. * s;
    let dy = if compact { 45. } else { 0. };
    line(map_x, dy - 11., width, &map, 16., TEXT);
    line(map_x, dy + 11., width, &versus, 14.5, MUTED);
    let mode_x = if compact { status } else { settings_end };
    line(mode_x, dy - 11., 108. * s, kind, 15.5, TEXT);
    line(mode_x, dy + 11., 108. * s, &clock, 14.5, MUTED);
    line(status, -11., 107. * s, result, 17., color);
    line(status, 11., 107. * s, &date, 14.5, MUTED);
    let tip = rect.right_center() - vec2(14., 0.) * s;
    for sign in [-1., 1.] {
        p.line_segment(
            [tip + vec2(-5., 5. * sign) * s, tip],
            Stroke::new(1.6_f32, if hot { PALE } else { GOLD }),
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if cut {
        response
            .on_hover_text(format!("{label}\n{versus}"))
            .clicked()
    } else {
        response.clicked()
    }
}
