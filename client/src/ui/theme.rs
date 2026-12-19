//! "Cartographer's atlas" menu theme.
//!
//! Shared palette, display font, painted map backdrop, compass rose, and
//! plaque buttons. Everything is drawn with the egui painter, so it stays
//! crisp at any resolution and needs no image assets. A painted map texture
//! can replace `paint_atlas_backdrop` later without touching the menus.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::sync::Arc;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke};

/// Menu palette: deep ink navy, aged gold, parchment text.
pub mod palette {
    use bevy_egui::egui::Color32;

    pub const INK_DEEP: Color32 = Color32::from_rgb(7, 13, 20);
    pub const INK: Color32 = Color32::from_rgb(20, 36, 50);
    pub const PLAQUE: Color32 = Color32::from_rgb(10, 18, 27);
    /// In-game panels: slightly translucent so the map reads through edges.
    pub const HUD: Color32 = Color32::from_rgba_premultiplied(9, 16, 24, 240);
    pub const BUTTON: Color32 = Color32::from_rgba_premultiplied(6, 11, 17, 170);
    pub const BUTTON_HOVER: Color32 = Color32::from_rgb(30, 50, 68);
    pub const GOLD: Color32 = Color32::from_rgb(212, 176, 104);
    pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(242, 212, 146);
    pub const GOLD_DIM: Color32 = Color32::from_rgb(132, 104, 58);
    pub const PARCHMENT: Color32 = Color32::from_rgb(232, 219, 188);
    pub const PARCHMENT_DIM: Color32 = Color32::from_rgb(150, 140, 118);
    pub const CARD_SELECTED: Color32 = Color32::from_rgb(38, 52, 58);
    /// Positive stats and bonuses: a muted verdigris that sits with gold.
    pub const BONUS: Color32 = Color32::from_rgb(150, 192, 150);
    pub const DANGER: Color32 = Color32::from_rgb(214, 120, 100);

    // Resource accents for the HUD.
    /// Ripe wheat.
    pub const FOOD: Color32 = Color32::from_rgb(230, 190, 92);
    pub const WOOD: Color32 = Color32::from_rgb(176, 130, 84);
    pub const STONE: Color32 = Color32::from_rgb(168, 172, 182);
    pub const GOLD_COIN: Color32 = Color32::from_rgb(242, 196, 64);
    pub const KNOWLEDGE: Color32 = Color32::from_rgb(150, 178, 236);
    /// Crude oil: near black, with a green-blue sheen.
    pub const OIL: Color32 = Color32::from_rgb(38, 44, 46);
}

use palette::*;

/// The team colour of an owner, for dots and swatches.
pub fn team_color(owner: Option<shared::PlayerId>) -> Color32 {
    let [r, g, b] = crate::render::team_rgb(owner);
    Color32::from_rgb(r, g, b)
}

/// A portrait's egui textures: its base and, for art in a player's colour,
/// its team layer with the colour to draw it in.
#[derive(Clone, Copy)]
pub struct Portrait {
    pub base: egui::TextureId,
    pub team: Option<(egui::TextureId, Color32)>,
}

impl Portrait {
    /// Register `layers` with egui, coloured for `owner`.
    pub fn register(
        contexts: &mut bevy_egui::EguiContexts,
        layers: &crate::render::Layered,
        owner: Option<shared::PlayerId>,
    ) -> Self {
        use bevy_egui::EguiTextureHandle;
        let base = contexts.add_image(EguiTextureHandle::Strong(layers.base.clone()));
        let team = layers.team.as_ref().map(|image| {
            // The layer holds shading divided by 1.3; multiply it back.
            let [r, g, b] = crate::render::team_rgb(owner);
            let up = |c: u8| (f32::from(c) * 1.3).min(255.0) as u8;
            (
                contexts.add_image(EguiTextureHandle::Strong(image.clone())),
                Color32::from_rgb(up(r), up(g), up(b)),
            )
        });
        Self { base, team }
    }

    /// Paint it over `rect`, multiplied by `tint` (white for as it is).
    pub fn paint(&self, painter: &egui::Painter, rect: egui::Rect, tint: Color32) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(self.base, rect, uv, tint);
        if let Some((team, color)) = self.team {
            painter.image(team, rect, uv, color * tint);
        }
    }
}

const DISPLAY_FONT: &str = "display";
/// Seconds the pointer rests on something before its tooltip shows.
const TOOLTIP_DELAY: f32 = 0.15;

fn display_family() -> FontFamily {
    FontFamily::Name(DISPLAY_FONT.into())
}

/// Install the theme: register Cinzel (SIL OFL, see
/// `assets/fonts/Cinzel-OFL.txt`) as the `display` font family, then restyle
/// egui's default widgets. The font is embedded so native and WASM match.
///
/// This takes two passes: egui activates new fonts only on the next pass, and
/// the style points window titles at the display family, which must already
/// exist or egui panics.
pub fn install_menu_fonts(mut contexts: EguiContexts, mut step: Local<u8>) {
    if *step >= 2 {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    if *step == 0 {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "cinzel".to_owned(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/fonts/Cinzel.ttf"
            ))),
        );
        // Fall back to the default fonts for glyphs Cinzel lacks.
        let mut family = vec!["cinzel".to_owned()];
        family.extend(
            fonts
                .families
                .get(&FontFamily::Proportional)
                .cloned()
                .unwrap_or_default(),
        );
        fonts.families.insert(display_family(), family);
        ctx.set_fonts(fonts);
        *step = 1;
    } else if ctx.fonts(|fonts| fonts.families().contains(&display_family())) {
        apply_atlas_style(ctx);
        *step = 2;
    }
}

/// Restyle egui's built-in widgets (windows, buttons, tooltips, text fields,
/// checkboxes) to match the atlas palette.
/// An area for a label shown over the map (the leader's plaque, the
/// placement prompt): it takes no pointer input, so clicks, scrolls and the
/// cursor go through it to the map beneath.
pub fn map_label(id: impl std::hash::Hash + std::fmt::Debug) -> egui::Area {
    egui::Area::new(egui::Id::new(id)).interactable(false)
}

fn apply_atlas_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(ctx.theme())).clone();
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(17.0, display_family()),
    );

    let shadow = egui::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    let v = &mut style.visuals;
    v.window_fill = HUD;
    v.panel_fill = HUD;
    v.window_stroke = Stroke::new(1.0_f32, GOLD_DIM);
    v.window_corner_radius = egui::CornerRadius::same(3);
    v.menu_corner_radius = egui::CornerRadius::same(3);
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.extreme_bg_color = INK_DEEP;
    v.faint_bg_color = BUTTON;
    v.selection.bg_fill = with_alpha(GOLD, 90);
    v.selection.stroke = Stroke::new(1.0_f32, GOLD_BRIGHT);
    v.hyperlink_color = GOLD;
    // Text in the interface is to be read, not selected: no text cursor over
    // labels, and no dragging a selection across them.
    style.interaction.selectable_labels = false;
    // Tooltips name buttons and explain costs, so they come up soon after
    // the pointer settles on something (egui waits half a second).
    style.interaction.tooltip_delay = TOOLTIP_DELAY;

    let w = &mut v.widgets;
    let radius = egui::CornerRadius::same(2);
    w.noninteractive.bg_fill = HUD;
    w.noninteractive.weak_bg_fill = HUD;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, GOLD_DIM);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, PARCHMENT);
    for (widget, fill, border, text) in [
        (&mut w.inactive, BUTTON, GOLD_DIM, PARCHMENT),
        (&mut w.hovered, BUTTON_HOVER, GOLD, GOLD_BRIGHT),
        (&mut w.active, CARD_SELECTED, GOLD_BRIGHT, GOLD_BRIGHT),
        (&mut w.open, BUTTON_HOVER, GOLD, GOLD_BRIGHT),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, border);
        widget.fg_stroke = Stroke::new(1.0_f32, text);
        widget.corner_radius = radius;
    }
    ctx.set_style_of(ctx.theme(), style);
}

/// The display font, or the default proportional font until fonts finish
/// installing (egui only activates new fonts on the next pass).
pub fn display_font(ctx: &egui::Context, size: f32) -> FontId {
    let family = display_family();
    if ctx.fonts(|fonts| fonts.families().contains(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

/// Lay out spaced display text.
pub fn display_galley(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    spacing: f32,
    color: Color32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: display_font(ui.ctx(), size),
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// [`display_galley`] on one line no wider than `max_width`, ending in "…"
/// where it has to be cut short.
pub fn display_galley_within(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    spacing: f32,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: display_font(ui.ctx(), size),
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    ui.painter().layout_job(job)
}

/// [`display_galley`] wrapped to `max_width` (no ellipsis).
pub fn display_galley_wrap(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    spacing: f32,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: display_font(ui.ctx(), size),
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width,
        ..Default::default()
    };
    job.halign = egui::Align::Center;
    ui.painter().layout_job(job)
}

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn dir(angle: f32) -> egui::Vec2 {
    vec2(angle.cos(), angle.sin())
}

/// Small filled diamond, the theme's ornament.
pub fn paint_diamond(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(0.0, -radius),
            center + vec2(radius, 0.0),
            center + vec2(0.0, radius),
            center + vec2(-radius, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Full-screen sea-chart backdrop: vignette, graticule, and portolan rhumb
/// lines radiating from two wind roses.
pub fn paint_atlas_backdrop(ctx: &egui::Context) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let rect = ctx.viewport_rect();
    let center = rect.center();

    // Radial vignette as a triangle fan: lighter ink in the middle.
    let radius = rect.size().length() * 0.6;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center + vec2(0.0, -rect.height() * 0.05), INK);
    let segments = 64;
    for i in 0..=segments {
        let angle = i as f32 / segments as f32 * TAU;
        mesh.colored_vertex(center + dir(angle) * radius, INK_DEEP);
    }
    for i in 1..=segments as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.rect_filled(rect, 0.0, INK_DEEP);
    painter.add(Shape::mesh(mesh));

    // Graticule: straight parallels, meridians bowing gently outward.
    let grid = Stroke::new(1.0_f32, with_alpha(GOLD, 16));
    let spacing = (rect.width().max(rect.height()) / 12.0).max(60.0);
    let mut y = center.y % spacing;
    while y < rect.bottom() {
        painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], grid);
        y += spacing;
    }
    let half_h = rect.height() * 0.5;
    let columns = (rect.width() / spacing / 2.0).ceil() as i32 + 1;
    for k in -columns..=columns {
        let offset = k as f32 * spacing;
        let points: Vec<Pos2> = (0..=24)
            .map(|step| {
                let y = rect.top() + rect.height() * step as f32 / 24.0;
                let t = (y - center.y) / half_h;
                pos2(center.x + offset * (1.0 - 0.10 * t * t), y)
            })
            .collect();
        painter.add(Shape::line(points, grid));
    }

    // Portolan rhumb lines: 32 rays per hub, the 8 principal winds stronger.
    let reach = rect.size().length();
    for hub in [
        pos2(
            rect.left() + rect.width() * 0.2,
            rect.top() + rect.height() * 0.3,
        ),
        pos2(
            rect.left() + rect.width() * 0.82,
            rect.top() + rect.height() * 0.7,
        ),
    ] {
        for i in 0..32 {
            let alpha = if i % 4 == 0 { 26 } else { 12 };
            let end = hub + dir(i as f32 / 32.0 * TAU) * reach;
            painter.line_segment([hub, end], Stroke::new(1.0_f32, with_alpha(GOLD, alpha)));
        }
        painter.circle_stroke(hub, 14.0, Stroke::new(1.0_f32, with_alpha(GOLD, 40)));
        paint_diamond(&painter, hub, 4.0, with_alpha(GOLD, 70));
    }
}

/// Eight-point compass rose with a ticked bezel. `sway` (radians) tilts the
/// star slightly, like a needle settling.
pub fn paint_compass_rose(painter: &Painter, center: Pos2, radius: f32, sway: f32) {
    let bezel = Stroke::new(1.5_f32, GOLD);
    painter.circle_filled(center, radius, with_alpha(INK_DEEP, 200));
    painter.circle_stroke(center, radius, bezel);
    painter.circle_stroke(center, radius * 0.86, Stroke::new(1.0_f32, GOLD_DIM));
    for i in 0..64 {
        let angle = i as f32 / 64.0 * TAU;
        let inner = if i % 8 == 0 { 0.76 } else { 0.86 };
        painter.line_segment(
            [
                center + dir(angle) * radius * inner,
                center + dir(angle) * radius * 0.97,
            ],
            Stroke::new(1.0_f32, if i % 8 == 0 { GOLD } else { GOLD_DIM }),
        );
    }

    // Intercardinal points first so the cardinal points overlap them.
    let north = -std::f32::consts::FRAC_PI_2 + sway;
    for (offset, length, width) in [(FRAC_PI_4, 0.55, 0.13), (0.0, 0.84, 0.17)] {
        for quarter in 0..4 {
            let angle = north + offset + quarter as f32 * std::f32::consts::FRAC_PI_2;
            let tip = center + dir(angle) * radius * length;
            let left = center + dir(angle - FRAC_PI_4) * radius * width;
            let right = center + dir(angle + FRAC_PI_4) * radius * width;
            painter.add(Shape::convex_polygon(
                vec![center, left, tip],
                GOLD_BRIGHT,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![center, tip, right],
                GOLD_DIM,
                Stroke::NONE,
            ));
        }
    }
    painter.circle_filled(center, radius * 0.07, INK_DEEP);
    painter.circle_stroke(center, radius * 0.07, Stroke::new(1.0_f32, GOLD));
}

/// Draw the plaque ornaments (inner gold rule and corner diamonds) on a frame.
pub fn paint_plaque_ornaments(painter: &Painter, rect: Rect) {
    let inner = rect.shrink(6.0);
    painter.rect_stroke(
        inner,
        2.0,
        Stroke::new(1.0_f32, with_alpha(GOLD, 110)),
        egui::StrokeKind::Inside,
    );
    for corner in [
        inner.left_top(),
        inner.right_top(),
        inner.left_bottom(),
        inner.right_bottom(),
    ] {
        paint_diamond(painter, corner, 4.0, GOLD);
    }
}

/// The outer frame for a menu plaque.
pub fn plaque_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(PLAQUE)
        .stroke(Stroke::new(1.0_f32, GOLD_DIM))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(32, 26))
}

/// Gold rule with a centre diamond.
pub fn paint_divider(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 12.0), egui::Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let stroke = Stroke::new(1.0_f32, GOLD_DIM);
    painter.line_segment([pos2(rect.left(), c.y), pos2(c.x - 10.0, c.y)], stroke);
    painter.line_segment([pos2(c.x + 10.0, c.y), pos2(rect.right(), c.y)], stroke);
    paint_diamond(painter, c, 4.0, GOLD);
}

/// How wide [`paint_heading`] draws `title` and `subtitle`. A column
/// narrower than this has the heading run out of its side, so a plaque that
/// may hold a long one takes its width from here.
pub fn heading_width(ui: &egui::Ui, title: &str, subtitle: &str) -> f32 {
    let title = display_galley(ui, title, 40.0, 3.0, GOLD_BRIGHT).size().x;
    let subtitle = if subtitle.is_empty() {
        0.0
    } else {
        display_galley(ui, subtitle, 15.0, 1.0, PARCHMENT_DIM)
            .size()
            .x
    };
    heading_divider(title).max(subtitle)
}

/// The width of the divider under a heading whose title is `title` wide.
fn heading_divider(title: f32) -> f32 {
    (title + 80.0).max(320.0)
}

/// Screen heading: display-font title, gold divider, and a muted subtitle.
pub fn paint_heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let galley = display_galley(ui, title, 40.0, 3.0, GOLD_BRIGHT);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley_with_override_text_color(
        rect.min + vec2(0.0, 2.0),
        galley.clone(),
        Color32::from_black_alpha(170),
    );
    ui.painter().galley(rect.min, galley, GOLD_BRIGHT);
    ui.add_space(4.0);
    paint_divider(ui, heading_divider(rect.width()));
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        let galley = display_galley(ui, subtitle, 15.0, 1.0, PARCHMENT_DIM);
        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, PARCHMENT_DIM);
    }
}

/// Darken whatever is behind a modal menu (used over the paused game).
pub fn paint_modal_scrim(ctx: &egui::Context) {
    let rect = ctx.viewport_rect();
    egui::Area::new(egui::Id::new("atlas_scrim"))
        .fixed_pos(rect.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(rect, 0.0, with_alpha(INK_DEEP, 215));
        });
}

/// Paint a selectable card (empire, leader). Selected cards get a bright
/// double border, a glow, and corner diamonds.
pub fn paint_card(painter: &Painter, rect: Rect, hovered: bool, selected: bool) {
    if selected || hovered {
        let alpha = if selected { 45 } else { 25 };
        painter.rect_stroke(
            rect.expand(3.0),
            4.0,
            Stroke::new(3.0_f32, with_alpha(GOLD, alpha)),
            egui::StrokeKind::Outside,
        );
    }
    let fill = match (selected, hovered) {
        (true, _) => CARD_SELECTED,
        (false, true) => BUTTON_HOVER,
        (false, false) => BUTTON,
    };
    let border = match (selected, hovered) {
        (true, _) => GOLD_BRIGHT,
        (false, true) => GOLD,
        (false, false) => GOLD_DIM,
    };
    painter.rect(
        rect,
        3.0,
        fill,
        Stroke::new(if selected { 1.5 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );
    if selected {
        paint_plaque_ornaments(painter, rect);
    }
}

/// A card with a word or a number on it, as wide as the text needs. When
/// not `enabled` it only shows the choice.
pub(super) fn text_chip(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    enabled: bool,
    min_size: egui::Vec2,
) -> egui::Response {
    let color = if selected {
        GOLD_BRIGHT
    } else if enabled {
        PARCHMENT
    } else {
        PARCHMENT_DIM
    };
    let font_size = (min_size.y * 0.375).round();
    let galley = display_galley(ui, text, font_size, 0.5, color);
    let size = egui::vec2((galley.size().x + 22.0).max(min_size.x), min_size.y);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        paint_card(ui.painter(), rect, enabled && response.hovered(), selected);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, color);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A plaque button. Disabled buttons are dimmed; callers add their own
/// tooltip explaining why.
pub fn atlas_button(
    ui: &mut egui::Ui,
    text: &str,
    size: egui::Vec2,
    enabled: bool,
) -> egui::Response {
    button_impl(ui, text, size, enabled, false)
}

/// A call-to-action plaque button (start, continue): gold border and text at rest.
pub fn atlas_button_primary(
    ui: &mut egui::Ui,
    text: &str,
    size: egui::Vec2,
    enabled: bool,
) -> egui::Response {
    button_impl(ui, text, size, enabled, true)
}

fn button_impl(
    ui: &mut egui::Ui,
    text: &str,
    size: egui::Vec2,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let pressed = hovered && response.is_pointer_button_down_on();
    let lit = hovered || (primary && enabled);
    let painter = ui.painter();

    if lit {
        let strength = if hovered { 1.0 } else { 0.6 };
        for (grow, alpha) in [(4.0, 18.0), (2.0, 40.0)] {
            painter.rect_stroke(
                rect.expand(grow),
                3.0,
                Stroke::new(2.0_f32, with_alpha(GOLD, (alpha * strength) as u8)),
                egui::StrokeKind::Outside,
            );
        }
    }
    let fill = if hovered || (primary && enabled) {
        BUTTON_HOVER
    } else {
        BUTTON
    };
    painter.rect(
        rect,
        2.0,
        fill,
        Stroke::new(1.0_f32, if lit { GOLD } else { GOLD_DIM }),
        egui::StrokeKind::Inside,
    );

    let color = match (enabled, lit) {
        (false, _) => with_alpha(PARCHMENT_DIM, 140),
        (true, true) => GOLD_BRIGHT,
        (true, false) => PARCHMENT,
    };
    let text_size = (size.y * 0.41).clamp(13.0, 24.0);
    let galley = display_galley(ui, text, text_size, text_size * 0.1, color);
    let offset = if pressed { 1.0 } else { 0.0 };
    let text_pos = rect.center() - galley.size() * 0.5 + vec2(0.0, offset);
    let gap = galley.size().x * 0.5 + 16.0;
    if hovered && gap + 6.0 < rect.width() * 0.5 {
        let y = rect.center().y + offset;
        paint_diamond(painter, pos2(rect.center().x - gap, y), 3.5, GOLD);
        paint_diamond(painter, pos2(rect.center().x + gap, y), 3.5, GOLD);
    }
    painter.galley(text_pos, galley, color);

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Lay out body text wrapped to `width`, cut to `max_rows` with an ellipsis.
pub fn wrapped_galley(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
    max_rows: usize,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// Frame for in-game HUD panels: compact plaque with a thin gold border.
pub fn hud_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(HUD)
        .stroke(Stroke::new(1.0_f32, GOLD_DIM))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(120),
        })
}

/// Corner diamonds for a HUD panel (lighter than the menu plaque ornaments).
pub fn paint_hud_ornaments(painter: &Painter, rect: Rect) {
    for corner in [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ] {
        paint_diamond(painter, corner, 3.0, GOLD);
    }
}

/// A small drawn icon for a resource, about 18 px across, centred on
/// `center`: a wheat sheaf, a log, a block of stone, a stack of gold coins,
/// or an open book.
pub fn paint_resource_glyph(painter: &Painter, center: Pos2, resource: shared::ResourceType) {
    paint_resource_glyph_scaled(painter, center, resource, 1.0);
}

/// Side of a resource glyph at scale 1, in points.
pub const RESOURCE_GLYPH: f32 = 17.0;

/// A resource's glyph at `scale` times its usual size (about
/// [`RESOURCE_GLYPH`] across), for prices set in small type.
pub fn paint_resource_glyph_scaled(
    painter: &Painter,
    center: Pos2,
    resource: shared::ResourceType,
    scale: f32,
) {
    let mut pen = Pen::default();
    resource_glyph(&mut pen, Pos2::ZERO, resource);
    let mut shape = Shape::Vec(pen.0);
    shape.transform(egui::emath::TSTransform::new(center.to_vec2(), scale));
    painter.add(shape);
}

/// Shapes drawn with a painter's calls, kept to be moved and scaled as one.
#[derive(Default)]
struct Pen(Vec<Shape>);

impl Pen {
    fn add(&mut self, shape: impl Into<Shape>) {
        self.0.push(shape.into());
    }
    fn circle(&mut self, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
        self.add(egui::epaint::CircleShape {
            center,
            radius,
            fill,
            stroke,
        });
    }
    fn circle_filled(&mut self, center: Pos2, radius: f32, fill: Color32) {
        self.add(Shape::circle_filled(center, radius, fill));
    }
    fn circle_stroke(&mut self, center: Pos2, radius: f32, stroke: Stroke) {
        self.add(Shape::circle_stroke(center, radius, stroke));
    }
    fn line_segment(&mut self, points: [Pos2; 2], stroke: Stroke) {
        self.add(Shape::line_segment(points, stroke));
    }
    fn rect(
        &mut self,
        rect: Rect,
        corner: f32,
        fill: Color32,
        stroke: Stroke,
        kind: egui::StrokeKind,
    ) {
        self.add(egui::epaint::RectShape::new(
            rect, corner, fill, stroke, kind,
        ));
    }
    fn rect_filled(&mut self, rect: Rect, corner: f32, fill: Color32) {
        self.add(Shape::rect_filled(rect, corner, fill));
    }
}

fn resource_glyph(painter: &mut Pen, center: Pos2, resource: shared::ResourceType) {
    let c = center;
    let outline = Stroke::new(1.0_f32, Color32::from_rgb(40, 30, 22));
    match resource {
        shared::ResourceType::Food => {
            let stalk = Stroke::new(1.4_f32, Color32::from_rgb(170, 128, 54));
            let tops = [vec2(-4.5, -5.5), vec2(0.0, -7.5), vec2(4.5, -5.5)];
            for top in tops {
                painter.line_segment([c + vec2(0.0, 8.0), c + top], stalk);
            }
            // Grain heads: pairs of kernels up the top of each stalk.
            for top in tops {
                let dir = top.normalized();
                let side = vec2(-dir.y, dir.x) * 1.6;
                for k in 0..3 {
                    let at = c + top - dir * (k as f32 * 2.2);
                    painter.circle_filled(at + side, 1.5, palette::FOOD);
                    painter.circle_filled(at - side, 1.5, palette::FOOD);
                }
                painter.circle_filled(c + top + dir * 1.2, 1.3, palette::FOOD);
            }
            // The tie around the sheaf.
            painter.line_segment(
                [c + vec2(-2.6, 3.0), c + vec2(2.6, 3.0)],
                Stroke::new(2.0_f32, Color32::from_rgb(140, 84, 44)),
            );
        }
        shared::ResourceType::Wood => {
            let body = Rect::from_min_max(c + vec2(-8.5, -4.0), c + vec2(4.0, 4.0));
            painter.rect(body, 2.5, palette::WOOD, outline, egui::StrokeKind::Inside);
            let grain = Stroke::new(1.0_f32, Color32::from_rgb(120, 82, 48));
            painter.line_segment([c + vec2(-7.0, -1.3), c + vec2(1.5, -1.3)], grain);
            painter.line_segment([c + vec2(-5.5, 1.6), c + vec2(2.5, 1.6)], grain);
            // The cut end, with its rings.
            let end = c + vec2(4.5, 0.0);
            painter.circle(end, 4.2, Color32::from_rgb(226, 190, 138), outline);
            painter.circle_stroke(
                end,
                2.3,
                Stroke::new(1.0_f32, Color32::from_rgb(160, 112, 66)),
            );
            painter.circle_filled(end, 0.8, Color32::from_rgb(160, 112, 66));
        }
        shared::ResourceType::Stone => {
            let p = |x: f32, y: f32| c + vec2(x, y);
            let top = vec![p(0.0, -7.0), p(7.0, -3.5), p(0.0, 0.0), p(-7.0, -3.5)];
            let left = vec![p(-7.0, -3.5), p(0.0, 0.0), p(0.0, 7.0), p(-7.0, 3.5)];
            let right = vec![p(0.0, 0.0), p(7.0, -3.5), p(7.0, 3.5), p(0.0, 7.0)];
            painter.add(Shape::convex_polygon(
                top,
                Color32::from_rgb(206, 208, 214),
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(left, palette::STONE, Stroke::NONE));
            painter.add(Shape::convex_polygon(
                right,
                Color32::from_rgb(118, 122, 132),
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(
                vec![
                    p(0.0, -7.0),
                    p(7.0, -3.5),
                    p(7.0, 3.5),
                    p(0.0, 7.0),
                    p(-7.0, 3.5),
                    p(-7.0, -3.5),
                ],
                outline,
            ));
            painter.line_segment(
                [p(-7.0, -3.5), p(0.0, 0.0)],
                Stroke::new(0.8_f32, Color32::from_rgb(90, 92, 100)),
            );
            painter.line_segment(
                [p(0.0, 0.0), p(7.0, -3.5)],
                Stroke::new(0.8_f32, Color32::from_rgb(90, 92, 100)),
            );
            painter.line_segment(
                [p(0.0, 0.0), p(0.0, 7.0)],
                Stroke::new(0.8_f32, Color32::from_rgb(90, 92, 100)),
            );
        }
        shared::ResourceType::Gold => {
            // Three coins stacked edge on, and one lying on top.
            let rim = Color32::from_rgb(176, 126, 30);
            for (i, dy) in [6.0, 3.0, 0.0].into_iter().enumerate() {
                let at = c + vec2(-1.5 + i as f32 * 0.8, dy);
                let band = Rect::from_center_size(at + vec2(0.0, 1.0), vec2(13.0, 3.0));
                painter.rect_filled(band, 1.5, rim);
                painter.add(egui::epaint::EllipseShape {
                    center: at,
                    radius: vec2(6.5, 2.4),
                    fill: palette::GOLD_COIN,
                    stroke: Stroke::new(0.8_f32, rim),
                    angle: 0.0,
                });
            }
            let top = c + vec2(2.5, -4.0);
            painter.circle(top, 5.0, palette::GOLD_COIN, Stroke::new(1.0_f32, rim));
            painter.circle_stroke(top, 3.0, Stroke::new(0.9_f32, rim));
            painter.circle_filled(
                top + vec2(-1.6, -1.6),
                1.0,
                Color32::from_rgb(255, 236, 170),
            );
        }
        shared::ResourceType::Knowledge => {
            // An open book: two pages meeting at the spine, with lines.
            let p = |x: f32, y: f32| c + vec2(x, y);
            let cover = Color32::from_rgb(70, 90, 150);
            let page = Color32::from_rgb(238, 232, 214);
            painter.add(Shape::convex_polygon(
                vec![p(0.0, 7.0), p(-8.5, 5.0), p(-8.5, -4.5), p(0.0, -2.5)],
                cover,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![p(0.0, 7.0), p(0.0, -2.5), p(8.5, -4.5), p(8.5, 5.0)],
                cover,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![p(0.0, 5.5), p(-7.5, 3.5), p(-7.5, -6.0), p(0.0, -4.0)],
                page,
                outline,
            ));
            painter.add(Shape::convex_polygon(
                vec![p(0.0, 5.5), p(0.0, -4.0), p(7.5, -6.0), p(7.5, 3.5)],
                page,
                outline,
            ));
            let ink = Stroke::new(0.8_f32, palette::KNOWLEDGE);
            for k in 0..3 {
                let y = -2.5 + k as f32 * 2.4;
                painter.line_segment([p(-6.0, y - 0.6), p(-1.5, y + 0.6)], ink);
                painter.line_segment([p(1.5, y + 0.6), p(6.0, y - 0.6)], ink);
            }
        }
        shared::ResourceType::Oil => {
            // A drop of crude: a round belly and a point, with a sheen.
            let p = |x: f32, y: f32| c + vec2(x, y);
            let rim = Color32::from_rgb(12, 14, 16);
            let belly = p(0.0, 2.5);
            painter.add(Shape::convex_polygon(
                vec![p(0.0, -8.0), p(4.6, 0.0), p(-4.6, 0.0)],
                palette::OIL,
                Stroke::NONE,
            ));
            painter.circle(belly, 5.4, palette::OIL, Stroke::new(0.9_f32, rim));
            painter.line_segment([p(0.0, -8.0), p(4.6, 0.0)], Stroke::new(0.9_f32, rim));
            painter.line_segment([p(0.0, -8.0), p(-4.6, 0.0)], Stroke::new(0.9_f32, rim));
            // The sheen: a curve of blue-green light, and a highlight.
            let sheen = Stroke::new(1.1_f32, Color32::from_rgb(70, 140, 150));
            painter.line_segment([p(-3.2, 3.4), p(-2.0, 5.4)], sheen);
            painter.circle_filled(p(-2.2, 0.4), 1.1, Color32::from_rgb(190, 220, 225));
        }
    }
}

/// A small figure (head and shoulders) for population.
pub fn paint_population_glyph(painter: &Painter, center: Pos2, color: Color32) {
    painter.circle_filled(center + vec2(0.0, -3.5), 3.2, color);
    let shoulders: Vec<Pos2> = (0..=10)
        .map(|i| {
            let angle = PI + PI * i as f32 / 10.0;
            center + vec2(0.0, 7.5) + vec2(angle.cos() * 6.5, angle.sin() * 5.5)
        })
        .collect();
    painter.add(Shape::convex_polygon(shoulders, color, Stroke::NONE));
}

/// A small keep with three merlons, for cities.
pub fn paint_city_glyph(painter: &Painter, center: Pos2, color: Color32) {
    // The keep's body, with a dark doorway.
    let body = Rect::from_center_size(center + vec2(0.0, 2.5), vec2(12.0, 9.0));
    painter.rect_filled(body, 0.0, color);
    for dx in [-4.5, 0.0, 4.5] {
        let merlon = Rect::from_center_size(pos2(center.x + dx, body.top() - 1.5), vec2(3.0, 3.0));
        painter.rect_filled(merlon, 0.0, color);
    }
    let door = Rect::from_min_max(
        pos2(center.x - 1.6, body.bottom() - 4.5),
        pos2(center.x + 1.6, body.bottom()),
    );
    painter.rect_filled(door, 1.5, palette::INK_DEEP);
}

/// Horizontal health or progress bar; colour runs from DANGER to BONUS.
pub fn paint_meter(painter: &Painter, rect: Rect, fraction: f32) {
    let fraction = fraction.clamp(0.0, 1.0);
    painter.rect_filled(rect, 1.0, INK_DEEP);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
    painter.rect_filled(fill, 1.0, DANGER.lerp_to_gamma(BONUS, fraction));
    painter.rect_stroke(
        rect,
        1.0,
        Stroke::new(1.0_f32, GOLD_DIM),
        egui::StrokeKind::Outside,
    );
}

/// A portrait clipped to a circle, in a gold-rimmed medallion. Without a
/// texture the medallion shows the compass rose instead.
pub fn paint_medallion(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    texture: Option<egui::TextureId>,
    lit: bool,
) {
    let rim = radius + 6.0;
    painter.circle_filled(center, rim, INK_DEEP);
    painter.circle_stroke(
        center,
        rim,
        Stroke::new(1.5_f32, if lit { GOLD_BRIGHT } else { GOLD }),
    );
    painter.circle_stroke(center, rim - 3.0, Stroke::new(1.0_f32, GOLD_DIM));
    for angle in [0.0, FRAC_PI_2, PI, PI + FRAC_PI_2] {
        paint_diamond(
            painter,
            center + rim * vec2(angle.cos(), angle.sin()),
            3.5,
            GOLD,
        );
    }

    match texture {
        Some(texture) => {
            // A fan of triangles: the circle's points map onto the square
            // texture's inscribed circle.
            const SEGMENTS: u32 = 48;
            let mut mesh = egui::Mesh::with_texture(texture);
            let vertex = |pos: Pos2, uv: Pos2| egui::epaint::Vertex {
                pos,
                uv,
                color: Color32::WHITE,
            };
            mesh.vertices.push(vertex(center, pos2(0.5, 0.5)));
            for i in 0..=SEGMENTS {
                let angle = TAU * i as f32 / SEGMENTS as f32;
                let dir = vec2(angle.cos(), angle.sin());
                mesh.vertices
                    .push(vertex(center + dir * radius, pos2(0.5, 0.5) + dir * 0.5));
            }
            for i in 1..=SEGMENTS {
                mesh.add_triangle(0, i, i + 1);
            }
            painter.add(Shape::mesh(mesh));
        }
        None => paint_compass_rose(painter, center, radius, 0.0),
    }
    painter.circle_stroke(center, radius, Stroke::new(1.25_f32, GOLD));
}

/// Shared frame for the larger menus. Stretch plain bands between ornaments.
pub(super) fn crown_window(
    ui: &egui::Ui,
    r: Rect,
    s: f32,
    frame: Option<egui::TextureId>,
    label: &str,
) {
    let p = ui.painter();
    let gold = Color32::from_rgb(227, 182, 104);
    let pale = Color32::from_rgb(255, 225, 166);
    if let Some(texture) = frame {
        // Stretch only the plain bands of pause.png. Keep both corners,
        // the central crest, and the diamonds at their original aspect.
        let xs = [
            r.left() - 28. * s,
            r.left() + 32. * s,
            r.center().x - 112. * s,
            r.center().x + 112. * s,
            r.right() - 32. * s,
            r.right() + 28. * s,
        ];
        let ys = [
            r.top() - 21. * s,
            r.top() + 71. * s,
            r.bottom() - 48. * s,
            r.bottom() + 40. * s,
        ];
        let u = [0., 60., 95., 347., 382., 442.];
        let v = [0., 104., 256., 344.];
        for j in 0..3 {
            for i in 0..5 {
                let dst = Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1]));
                let src = Rect::from_min_max(pos2(u[i], v[j]), pos2(u[i + 1], v[j + 1]));
                crown_sprite(p, texture, dst, src, Color32::WHITE);
            }
        }
    } else {
        p.rect(
            r,
            4.,
            palette::INK,
            Stroke::new(1., gold),
            egui::StrokeKind::Inside,
        );
    }
    let title = display_galley(ui, label, 34. * s, 1.6 * s, pale);
    let y = if frame.is_some() { 73. } else { 49. };
    let at = r.center_top() + vec2(0., y * s) - title.size() * 0.5;
    p.galley_with_override_text_color(
        at + vec2(0., 1.5 * s),
        title.clone(),
        Color32::from_black_alpha(140),
    );
    p.galley(at, title, pale);
}

/// Shared by Settings, match setup and the match-start preference on a tip.
/// Returns the matching foreground color for the state label.
pub(super) fn crown_switch(p: &Painter, track: Rect, value: bool, hot: bool) -> Color32 {
    let s = track.height() / 26.;
    let pale = Color32::from_rgb(255, 225, 166);
    let (bg, fg) = if value {
        (Color32::from_rgb(112, 82, 39), pale)
    } else {
        (palette::INK_DEEP, Color32::from_rgb(186, 195, 201))
    };
    p.rect(
        track,
        (13. * s) as u8,
        bg,
        Stroke::new(
            if hot { 2. } else { 1. },
            if hot { pale } else { fg.gamma_multiply(0.7) },
        ),
        egui::StrokeKind::Inside,
    );
    let at = track.center() + vec2(if value { 13. } else { -13. } * s, 0.);
    p.circle_filled(at + vec2(0., s), 10. * s, Color32::from_black_alpha(70));
    p.circle_filled(at, 9. * s, fg);
    fg
}

/// Paint the gold button even before the sheet arrives. Returns its text color.
pub(super) fn crown_primary(
    p: &Painter,
    r: Rect,
    frame: Option<egui::TextureId>,
    hot: bool,
) -> Color32 {
    if let Some(texture) = frame {
        crown_sprite(
            p,
            texture,
            r,
            Rect::from_min_size(pos2(8., 352.), vec2(326., 52.)),
            Color32::WHITE,
        );
    } else {
        p.rect_filled(r, 3., Color32::from_rgb(227, 182, 104));
    }
    if hot {
        p.rect_filled(r, 3., Color32::from_white_alpha(30));
    }
    Color32::from_rgb(40, 29, 18)
}

/// The shared Crown sheet uses 442 × 512 design points (two texels per point).
pub fn crown_sprite(
    painter: &Painter,
    texture: egui::TextureId,
    dst: Rect,
    src: Rect,
    tint: Color32,
) {
    let uv = egui::emath::RectTransform::from_to(
        Rect::from_min_size(Pos2::ZERO, vec2(442., 512.)),
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
    );
    painter.image(texture, dst, uv.transform_rect(src), tint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Align2, Rect};

    /// One pass with the pointer at `pointer`: a map label and, beside it, an
    /// ordinary panel, both in the HUD's style.
    fn frame(ctx: &egui::Context, pointer: egui::Pos2) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        ctx.begin_pass(input);
        apply_atlas_style(ctx);
        map_label("label")
            .anchor(Align2::CENTER_TOP, [0.0, 100.0])
            .show(ctx, |ui| {
                ui.label("Placing Lumber Mill");
                ui.allocate_exact_size(vec2(300.0, 60.0), egui::Sense::hover());
            });
        egui::Area::new(egui::Id::new("panel"))
            .fixed_pos(pos2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.allocate_exact_size(vec2(200.0, 200.0), egui::Sense::click());
            });
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn clicks_go_through_labels_over_the_map() {
        let ctx = egui::Context::default();
        // On the label: the map gets the pointer.
        for _ in 0..2 {
            frame(&ctx, pos2(720.0, 120.0));
        }
        assert!(!crate::ui::pointer_over_ui(&ctx));
        assert!(!crate::ui::ui_wants_pointer(&ctx));
        // On an ordinary panel: the interface does.
        for _ in 0..2 {
            frame(&ctx, pos2(50.0, 50.0));
        }
        assert!(crate::ui::pointer_over_ui(&ctx));
    }

    #[test]
    fn interface_text_is_not_selectable() {
        let ctx = egui::Context::default();
        frame(&ctx, pos2(720.0, 120.0));
        assert!(!ctx.style_of(ctx.theme()).interaction.selectable_labels);
    }

    #[test]
    fn tooltips_come_up_soon() {
        let ctx = egui::Context::default();
        frame(&ctx, pos2(720.0, 120.0));
        assert_eq!(
            ctx.style_of(ctx.theme()).interaction.tooltip_delay,
            TOOLTIP_DELAY
        );
        assert!(TOOLTIP_DELAY < 0.5);
    }
}
