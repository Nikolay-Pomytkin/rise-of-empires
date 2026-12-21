//! Shared contents for rich HUD tooltips. Keep egui's tooltip parenting,
//! placement and delay so moving between adjacent tiles still works.

use bevy_egui::egui::{self, pos2, vec2, Color32, FontId, Rect, Stroke, Ui};

use super::theme::{self, palette};

pub(crate) fn heading(ui: &mut Ui, title: &str, hotkey: Option<&str>) {
    heading_with_picture(ui, title, hotkey, None);
}

/// Unit upgrades and rare sites show a portrait alongside the name. Reserve space
/// for both it and the shortcut before wrapping a long name.
pub(crate) fn heading_with_picture(
    ui: &mut Ui,
    title: &str,
    hotkey: Option<&str>,
    picture: Option<theme::Portrait>,
) {
    let width = (ui.ctx().viewport_rect().width() - 36.).clamp(1., 300.);
    ui.set_width(width);
    ui.spacing_mut().item_spacing = vec2(8., 4.);
    let key = hotkey.map(|key| {
        ui.painter()
            .layout_no_wrap(key.to_owned(), FontId::monospace(13.), palette::GOLD_BRIGHT)
    });
    let cap = key.as_ref().map_or(0., |k| (k.size().x + 12.).max(22.));
    let left = if picture.is_some() { 60. } else { 0. };
    let right = if key.is_some() { cap + 8. } else { 0. };
    let title = ui.painter().layout(
        title.to_owned(),
        theme::display_font(ui.ctx(), 17.),
        palette::GOLD_BRIGHT,
        (width - left - right).max(1.),
    );
    let height = title
        .size()
        .y
        .max(if picture.is_some() { 52. } else { 23. });
    let (row, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let p = ui.painter();
    if let Some(picture) = picture {
        let icon = Rect::from_center_size(row.left_center() + vec2(26., 0.), vec2(52., 52.));
        picture.paint(p, icon, Color32::WHITE);
    }
    let at = pos2(row.left() + left, row.center().y - title.size().y / 2.);
    p.galley(at, title, palette::GOLD_BRIGHT);
    if let Some(key) = key {
        let box_rect =
            Rect::from_center_size(row.right_center() - vec2(cap / 2., 0.), vec2(cap, 22.));
        p.rect(
            box_rect,
            3.,
            palette::INK_DEEP,
            Stroke::new(1., palette::GOLD_DIM),
            egui::StrokeKind::Inside,
        );
        p.galley(
            box_rect.center() - key.size() / 2.,
            key,
            palette::GOLD_BRIGHT,
        );
    }
    ui.separator();
}

pub(crate) fn line(ui: &mut Ui, text: &str, colour: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(14.).color(colour)).wrap());
}
