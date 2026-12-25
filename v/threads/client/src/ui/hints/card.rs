//! Live hints use the compact guide card. Icons are the same medallions the
//! match tips already show for the same subjects.

use bevy::prelude::{Assets, Image};
use bevy_egui::{
    egui::{pos2, vec2, Context, Rect, TextureId, Ui},
    EguiContexts, EguiTextureHandle,
};
use shared::{BuildingType, UnitType};

use super::Hint;
use crate::settings::Settings;
use crate::ui::{
    guide_card::{Card, Layout, Style},
    play_menu::frame,
    BuildIcons, UnitIcons,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Icon {
    Building(BuildingType),
    Unit(UnitType, u8),
}

fn icon(hint: Hint) -> Icon {
    match hint {
        // Citizens tip.
        Hint::IdleCitizens => Icon::Unit(UnitType::Citizen, 1),
        // Resource storage tip.
        Hint::StorageFull => Icon::Building(BuildingType::Granary),
        // Attack move tip.
        Hint::UnderAttack => Icon::Unit(UnitType::Infantry, 4),
        // Library: military research raises the cap, and an age is advanced there.
        Hint::PopulationCap | Hint::NewAge => Icon::Building(BuildingType::Library),
    }
}

pub(super) fn picture(
    hint: Hint,
    contexts: &mut EguiContexts,
    images: &Assets<Image>,
    buildings: &BuildIcons,
    units: &UnitIcons,
) -> Option<TextureId> {
    let handle = match icon(hint) {
        Icon::Building(kind) => buildings.0.get(&kind),
        Icon::Unit(kind, tier) => units.0.get(&(kind, tier)),
    }
    .map(|art| &**art);
    handle
        .filter(|handle| images.contains(handle.id()))
        .map(|handle| contexts.add_image(EguiTextureHandle::Weak(handle.id())))
}

pub(super) fn hint_card<'a>(
    hint: Hint,
    settings: &'a Settings,
    frame: Option<TextureId>,
    picture: Option<TextureId>,
) -> Card<'a> {
    Card {
        style: Style::Compact(settings),
        frame,
        picture,
        kicker: "HINT".to_owned(),
        title: hint.title(),
        lead: hint.lead().map(|part| settings.keys.fill(part)),
        detail: settings.keys.fill(hint.detail()),
        note: None,
        body: 0.,
    }
}

fn dismiss_rect(layout: &Layout) -> Rect {
    let s = layout.scale;
    let r = layout.panel;
    let inner = r.shrink2(vec2(layout.inset, 0.));
    let mid = r.bottom() - layout.footer * 0.5;
    let size = vec2(99., 36.) * s;
    Rect::from_min_size(pos2(inner.right() - size.x, mid - size.y * 0.5), size)
}

/// Only a visible card spends time. Ignore egui's invisible sizing pass
/// and avoid charging twice when it repeats a frame.
pub(super) fn show(
    ctx: &Context,
    hint: Hint,
    settings: &Settings,
    frame: Option<TextureId>,
    picture: Option<TextureId>,
    opacity: f32,
) -> Option<bool> {
    hint_card(hint, settings, frame, picture).show_faded(ctx, "hint", 0., opacity, |ui, layout| {
        let clicked = dismiss(ui, layout, frame);
        (ui.is_visible() && opacity > 0. && (ctx.current_pass_index() == 0 || clicked))
            .then_some(clicked)
    })
}

/// The same gold control as a compact tip's Dismiss. "Got it" still puts
/// the hint away without forgetting that it has been seen.
pub(super) fn dismiss(ui: &Ui, layout: &Layout, frame: Option<TextureId>) -> bool {
    frame::action_button(ui, dismiss_rect(layout), "Got it", frame, true, true)
}

#[cfg(test)]
mod tests {
    use super::{dismiss_rect, hint_card, icon, Icon};
    use crate::settings::{HudLayout, Settings};
    use crate::ui::{self, hints::Hint};
    use bevy_egui::egui::{self, pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect};
    use shared::{BuildingType, UnitType};

    fn pass<T>(
        ctx: &egui::Context,
        size: egui::Vec2,
        events: Vec<Event>,
        draw: impl FnOnce() -> T,
    ) -> T {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        });
        ui::limits::start_column(ctx, ui::top_bar::height(ctx));
        let result = draw();
        ctx.end_pass().drop_without_applying_deltas();
        result
    }

    fn press(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn show(ctx: &egui::Context, hint: Hint, settings: &Settings) -> bool {
        super::show(ctx, hint, settings, None, None, 1.).unwrap_or(false)
    }

    #[test]
    fn each_hint_reuses_a_tip_medallion() {
        assert_eq!(icon(Hint::IdleCitizens), Icon::Unit(UnitType::Citizen, 1));
        assert_eq!(
            icon(Hint::StorageFull),
            Icon::Building(BuildingType::Granary)
        );
        assert_eq!(
            icon(Hint::PopulationCap),
            Icon::Building(BuildingType::Library)
        );
        assert_eq!(icon(Hint::UnderAttack), Icon::Unit(UnitType::Infantry, 4));
        assert_eq!(icon(Hint::NewAge), Icon::Building(BuildingType::Library));
    }

    #[test]
    fn every_hint_fits_both_huds_and_keeps_its_footer_clear() {
        let ctx = egui::Context::default();
        for hud_layout in [HudLayout::Crown, HudLayout::Classic] {
            let settings = Settings {
                hud_layout,
                ..Settings::default()
            };
            for size in [
                vec2(1366., 768.),
                vec2(1280., 720.),
                vec2(960., 600.),
                vec2(720., 480.),
            ] {
                let screen = Rect::from_min_size(Pos2::ZERO, size);
                pass(&ctx, size, vec![], || {
                    let hud = ui::bar_layout(screen, &settings);
                    let floor = hud.minimap.top().min(hud.panel_top());
                    for hint in Hint::ALL {
                        let layout = hint_card(hint, &settings, None, None)
                            .layout(&ctx)
                            .unwrap_or_else(|| panic!("{} {:?}", hint.title(), size));
                        assert!(
                            screen.contains_rect(layout.panel),
                            "{} {:?} {:?}",
                            hint.title(),
                            size,
                            layout.panel
                        );
                        assert!(layout.panel.top() >= ui::top_bar::height(&ctx));
                        assert!(
                            layout.panel.bottom() + 6. <= floor,
                            "{} {:?} bottom {} hud {}",
                            hint.title(),
                            size,
                            layout.panel.bottom(),
                            floor
                        );
                        assert!(
                            layout.lead.size().y + layout.detail.size().y + 10. * layout.scale
                                < layout.panel.height() - layout.header - layout.footer,
                            "{}",
                            hint.title()
                        );
                        let footer = Rect::from_min_max(
                            pos2(layout.panel.left(), layout.panel.bottom() - layout.footer),
                            layout.panel.right_bottom(),
                        );
                        let button = dismiss_rect(&layout);
                        assert!(footer.contains_rect(button), "{}", hint.title());
                        for text in [&layout.lead, &layout.detail] {
                            assert!(!text.elided, "{}", hint.title());
                            assert!(text.size().x <= layout.panel.width() - 2. * layout.inset + 1.);
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn a_hint_sits_under_one_pin_and_waits_when_the_column_is_full() {
        let ctx = egui::Context::default();
        let size = vec2(1366., 768.);
        let settings = Settings::default();
        let hint = Hint::UnderAttack;
        pass(&ctx, size, vec![], || {
            let hud = ui::bar_layout(ctx.content_rect(), &settings);
            let floor = hud.minimap.top().min(hud.panel_top()) - 10.;
            let strip = ui::top_bar::height(&ctx) + 12.;
            let roomy = floor - 250.;
            assert!(
                roomy > strip,
                "this screen should leave a compact card under one pin"
            );
            ui::limits::column_reaches(&ctx, roomy);
            let layout = hint_card(hint, &settings, None, None)
                .layout(&ctx)
                .expect("one pin still leaves a compact card");
            assert!(layout.panel.top() >= roomy + 8. - 0.5);
            assert!(layout.panel.bottom() <= floor + 0.5);
        });
        pass(&ctx, size, vec![], || {
            let hud = ui::bar_layout(ctx.content_rect(), &settings);
            let floor = hud.minimap.top().min(hud.panel_top()) - 10.;
            ui::limits::column_reaches(&ctx, floor - 100.);
            assert!(hint_card(hint, &settings, None, None)
                .layout(&ctx)
                .is_none());
        });
    }

    #[test]
    fn a_full_column_neither_records_nor_expires_the_pending_hint() {
        let ctx = egui::Context::default();
        let size = vec2(1280., 720.);
        let settings = Settings::default();
        let hint = Hint::UnderAttack;
        let mut hints = crate::ui::hints::Hints {
            shown: Some((hint, 0.)),
            ..Default::default()
        };
        let mut draw = |blocked| {
            pass(&ctx, size, vec![], || {
                if blocked {
                    ui::limits::column_reaches(&ctx, size.y);
                }
                hints.show(&settings, 0.25, |kind, opacity| {
                    super::show(&ctx, kind, &settings, None, None, opacity)
                })
            })
        };
        for _ in 0..120 {
            assert_eq!(draw(true), None);
        }
        assert_eq!(draw(false), None, "the sizing pass is invisible");
        assert_eq!(draw(false), Some(hint));
        assert_eq!(hints.shown, Some((hint, 0.25)));
    }

    #[test]
    fn got_it_dismisses_and_the_map_stays_clickable() {
        let ctx = egui::Context::default();
        let size = vec2(1280., 720.);
        let settings = Settings::default();
        let hint = Hint::IdleCitizens;
        let layout = pass(&ctx, size, vec![], || {
            hint_card(hint, &settings, None, None).layout(&ctx).unwrap()
        });
        let button = dismiss_rect(&layout).center();
        let on_card = layout.panel.left_top() + vec2(40., 28.);
        let on_map = pos2(48., 220.);
        let draw = |events| {
            pass(&ctx, size, events, || {
                let dismissed = show(&ctx, hint, &settings);
                (dismissed, ui::ui_wants_pointer(&ctx))
            })
        };
        draw(vec![]);
        draw(vec![]);
        draw(vec![Event::PointerMoved(button)]);
        assert!(!draw(press(button, true)).0);
        let (dismissed, _) = draw(press(button, false));
        assert!(dismissed);
        assert!(!ctx.egui_wants_keyboard_input());

        draw(vec![Event::PointerMoved(on_card)]);
        let (dismissed, blocked) = draw(press(on_card, true));
        assert!(!dismissed);
        assert!(blocked);
        assert!(!draw(press(on_card, false)).0);

        draw(vec![Event::PointerMoved(on_map)]);
        assert!(!draw(press(on_map, true)).1);
        assert!(!draw(press(on_map, false)).0);
    }
}
