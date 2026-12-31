use std::sync::Arc;

use egui::{FontId, Galley, Painter, Shape};
use sim::conquest::{reward, Neutral};

use super::*;

pub(super) struct Label {
    pub index: usize,
    pub rect: Rect,
    words: Arc<Galley>,
    detail: Option<Arc<Galley>>,
    supply: Option<(shared::ResourceType, u32)>,
}

impl Label {
    // All leaders go beneath all pins and plaques.
    pub fn leader(&self, p: &Painter, pin: &Pin) {
        let at = self.rect.clamp(pin.at);
        if at.distance(pin.at) > pin.radius.max(pin.detail * 24.) + 8. {
            let start = pin.at + (at - pin.at).normalized() * (pin.radius + 3.);
            p.line_segment([start, at], (2., INK_DEEP));
            p.line_segment([start, at], (1., PARCHMENT));
        }
    }

    pub fn paint(&self, p: &Painter, pin: &Pin, hover: bool) {
        let strong = hover || pin.important();
        let ink = if strong { GOLD_BRIGHT } else { PARCHMENT };
        let rim = if hover || pin.selected || pin.source {
            GOLD_BRIGHT
        } else if pin.moving {
            super::chart::MARCH
        } else {
            pin.owner
                .unwrap_or(if pin.adjacent { GOLD } else { GOLD_DIM })
        };
        let mut title = self.rect;
        if let Some((resource, amount)) = self.supply {
            title.max.y -= 21.;
            let width = 48.
                + self
                    .detail
                    .as_ref()
                    .map_or(0., |detail| detail.size().x + 22.);
            let center = title.center_bottom() + vec2(0., 10.);
            let r = Rect::from_center_size(center, vec2(width, 21.));
            p.rect_filled(r, 4, HUD);
            let x = r.left();
            theme::paint_resource_glyph_scaled(p, pos2(x + 11., center.y), resource, 0.86);
            p.text(
                pos2(x + 21., center.y),
                egui::Align2::LEFT_CENTER,
                format!("+{amount}"),
                FontId::proportional(12.5),
                PARCHMENT,
            );
            if let Some(detail) = &self.detail {
                let seal = pos2(x + 51., center.y);
                let card = Rect::from_center_size(seal, vec2(10., 14.));
                p.rect_filled(card, 2, Color32::from_rgb(107, 46, 31));
                p.rect_stroke(card, 2, (1., GOLD_BRIGHT), StrokeKind::Inside);
                theme::paint_diamond(p, seal, 2.7, GOLD_BRIGHT);
                p.galley(
                    pos2(x + 61., center.y - detail.size().y / 2.),
                    Arc::clone(detail),
                    GOLD_BRIGHT,
                );
            }
        } else if let Some(detail) = &self.detail {
            title.max.y -= detail.size().y + 4.;
            let center = pos2(
                title.center().x,
                title.bottom() + 2. + detail.size().y * 0.5,
            );
            let r = Rect::from_center_size(center, detail.size() + vec2(14., 3.));
            p.rect_filled(r, 3, HUD);
            p.galley(center - detail.size() * 0.5, Arc::clone(detail), PARCHMENT);
        }
        p.rect_filled(
            title,
            4,
            if strong {
                HUD
            } else {
                HUD.gamma_multiply(0.91)
            },
        );
        p.rect_stroke(
            title,
            4,
            Stroke::new(if strong { 1.35 } else { 0.9 }, rim),
            StrokeKind::Inside,
        );
        let mut text = title.center() - self.words.size() * 0.5;
        if pin.capital {
            text.x += 11.;
            crown(
                p,
                pos2(text.x - 14., title.center().y),
                7.,
                if pin.captured {
                    PARCHMENT_DIM
                } else {
                    GOLD_BRIGHT
                },
            );
        }
        p.galley_with_override_text_color(text, Arc::clone(&self.words), ink);
    }
}

fn place(at: Pos2, pad: f32, size: Vec2, free: Rect, occupied: &[Rect]) -> Option<Rect> {
    // Prefer a short caption. In the European cluster, try the open space
    // diagonally offshore before suppressing a lower-priority name.
    let margin = size * 0.5 + Vec2::splat(pad);
    let mut fallback = None;
    for more in [0., 14., 28.] {
        let x = margin.x + more;
        let y = margin.y + more;
        for delta in [
            vec2(0., y),
            vec2(0., -y),
            vec2(x, 0.),
            vec2(-x, 0.),
            vec2(-x, y),
            vec2(x, y),
            vec2(-x, -y),
            vec2(x, -y),
        ] {
            let rect = Rect::from_center_size(at + delta, size);
            if free.contains_rect(rect) && !occupied.iter().any(|r| r.intersects(rect)) {
                let leader = Rect::from_two_pos(at, rect.clamp(at));
                if !occupied
                    .iter()
                    .any(|r| !r.contains(at) && r.intersects(leader))
                {
                    return Some(rect);
                }
                fallback.get_or_insert(rect);
            }
        }
    }
    fallback
}

pub(super) fn objective(pin: &Pin, neutral: Neutral) -> &'static str {
    if pin.moving {
        "Move army"
    } else if pin.owner.is_some() {
        reward(&pin.region.id).label()
    } else {
        match neutral {
            Neutral::Hold => "Hold · 4 min",
            Neutral::Claim => "Free claim",
            Neutral::Settle => "Build a city",
            Neutral::Stronghold => "Stronghold",
        }
    }
}

pub(super) fn layout(
    ui: &egui::Ui,
    board: &Board,
    pins: &[Pin],
    rect: Rect,
    nav: Rect,
    income: Option<Rect>,
    scale: f32,
) -> Vec<Label> {
    let mut occupied = vec![nav.expand(5.)];
    if let Some(income) = income {
        occupied.push(income.expand(4.));
    }
    let mut order = Vec::new();
    let wonders = pins.iter().any(|pin| pin.wonder.is_some());
    // Reserve the arrowhead between the army and a nearby destination.
    // In particular the Rhine's objective can otherwise cover Rome's arrow.
    if let Some(origin) = pins.iter().find(|p| p.source) {
        let from = &origin.region.id;
        for to in pins.iter().filter(|p| p.adjacent) {
            let delta = to.at - origin.at;
            if (65.0..320.).contains(&delta.length())
                && board.provinces()[from].routes.contains_key(&to.region.id)
            {
                let leg = super::chart::Leg::new(board, from, &to.region.id);
                occupied.push(Rect::from_center_size(
                    origin.at + leg.arrow_offset(scale),
                    Vec2::splat(22.),
                ));
            }
        }
    }
    for (i, pin) in pins.iter().enumerate() {
        let extent = pin
            .radius
            .max(if pin.strength.is_some() { 11. } else { 0. })
            + if pin.important() || pin.capital {
                5.
            } else {
                2.
            };
        occupied.push(pin.bounds().expand(extent - pin.radius));
        if rect.contains(pin.at)
            && (!wonders || pin.wonder.is_some() || pin.selected || pin.source)
            && (pin.wonder.is_some()
                || pin.important()
                || pin.capital
                || pin.army
                || pin.fort
                || (pin.goods && pin.prize.is_some())
                || scale >= 1.05)
        {
            order.push(i);
        }
    }
    order.sort_by_key(|&i| {
        let pin = &pins[i];
        (
            pin.wonder.is_none(),
            !pin.selected,
            !pin.source,
            !pin.adjacent,
            !pin.home,
            !pin.capital,
            !pin.army,
        )
    });
    let mut labels = Vec::new();
    for index in order {
        let pin = &pins[index];
        let Some(province) = board.provinces().get(&pin.region.id) else {
            continue;
        };
        let size = (11. + scale).clamp(11.5, 14.);
        let name = pin.wonder.map_or(province.name.as_str(), |w| w.name());
        let words = theme::display_galley(ui, name, size, 0.38, PARCHMENT);
        let supply = (pin.goods && (scale >= 1.05 || pin.important() || pin.prize.is_some()))
            .then(|| province.good.yield_per_minute());
        let detail = if let Some(w) = pin.wonder {
            Some(ui.painter().layout_no_wrap(
                w.bonus().to_owned(),
                FontId::proportional(13.),
                GOLD_BRIGHT,
            ))
        } else if supply.is_some() {
            pin.prize.map(|card| {
                use sim::conquest::Card;
                let text = match card {
                    Card::Reinforcements => "Troops",
                    Card::Provisions => "Provisions",
                    Card::Engineers => "Engineers",
                    Card::Fleet => "Convoy",
                };
                ui.painter()
                    .layout_no_wrap(text.to_owned(), FontId::proportional(12.), GOLD_BRIGHT)
            })
        } else if pin.adjacent && scale >= 2.7 && !pin.source {
            let label = objective(pin, province.neutral);
            Some(ui.painter().layout_no_wrap(
                label.to_owned(),
                FontId::proportional(12.),
                PARCHMENT,
            ))
        } else {
            None
        };
        let mut box_size = words.size() + vec2(if pin.capital { 40. } else { 19. }, 7.);
        if supply.is_some() {
            box_size.x = box_size
                .x
                .max(48. + detail.as_ref().map_or(0., |d| d.size().x + 22.));
            box_size.y += 21.;
        } else if let Some(second) = &detail {
            box_size.x = box_size.x.max(second.size().x + 16.);
            box_size.y += second.size().y + 4.;
        }
        let gap = pin
            .radius
            .max(pin.detail * 23.)
            .max(if pin.strength.is_some() { 12. } else { 0. })
            + if pin.important() || pin.capital {
                6.
            } else {
                3.
            };
        if let Some(bounds) = place(pin.at, gap, box_size, rect.shrink(4.), &occupied) {
            occupied.push(bounds.expand(3.));
            labels.push(Label {
                index,
                rect: bounds,
                words,
                supply,
                detail,
            });
        }
    }
    labels
}

// Slots in the offline sheet. Keep culture independent of the territory
// so a shuffled capital and a captured one show the current controller.
pub(super) fn settlement(owner: Option<&EmpireId>, era: u8, fort: bool) -> usize {
    if fort {
        return match era {
            3 => 10,
            4 => 11,
            _ => 3,
        };
    }
    let family = match owner.map(|id| id.0.as_str()) {
        Some("romans" | "greeks") => 1,
        Some("chinese" | "japanese" | "koreans") => 2,
        _ => 0,
    };
    match era {
        1 => family,
        2 => family + 4,
        3 => 8,
        _ => 9,
    }
}

pub(in crate::conquest) fn piece(
    p: &Painter,
    sheet: egui::TextureId,
    slot: usize,
    at: Pos2,
    width: f32,
) {
    let uv = Rect::from_min_size(
        pos2((slot % 4) as f32 * 0.25, (slot / 4) as f32 * 0.25),
        Vec2::splat(0.25),
    );
    p.image(
        sheet,
        Rect::from_center_size(at, Vec2::splat(width)),
        uv,
        Color32::WHITE,
    );
}

pub(super) fn miniature(p: &Painter, pin: &Pin, sheet: egui::TextureId, era: u8, hover: bool) {
    let s = pin.detail;
    let at = pin.at;
    let team = pin.owner.unwrap_or(GOLD_DIM);
    let offset = |x, y| at + vec2(x, y) * s;
    let town = if pin.army { offset(-16., -3.) } else { at };
    let light = hover || pin.selected || pin.source;
    let rim = if light { GOLD_BRIGHT } else { PARCHMENT };
    let wide = if pin.capital { 62. } else { 43. };
    let shadow = |at, r| {
        p.add(egui::epaint::EllipseShape::filled(
            at,
            vec2(r, r * 0.42) * s,
            Color32::from_black_alpha(112),
        ))
    };
    shadow(town + vec2(0., 9.) * s, wide * 0.48);
    if pin.owner.is_some() {
        let top = town + vec2(-wide * 0.37, -40.) * s;
        let end = top + vec2(0., 43.) * s;
        p.line_segment([top, end], (3., INK_DEEP));
        p.line_segment([top, end], (1.4, GOLD));
        let flag = vec![
            top,
            top + vec2(26., 4.) * s,
            top + vec2(21., 15.) * s,
            top + vec2(0., 16.) * s,
        ];
        p.add(Shape::convex_polygon(flag, team, (1., rim)));
        theme::paint_diamond(p, top + vec2(9., 8.) * s, 3. * s, PARCHMENT);
    }
    piece(p, sheet, pin.town, town, wide * s);
    if pin.army {
        let base = offset(23., 12.);
        shadow(base + vec2(0., 3.) * s, 26.);
        let r = vec2(23., 8.5) * s;
        p.add(egui::epaint::EllipseShape::filled(base, r, team));
        p.add(egui::epaint::EllipseShape::stroke(
            base,
            r,
            (if pin.source { 2.5 } else { 1. }, rim),
        ));
        piece(p, sheet, 11 + usize::from(era), pin.rider(), 46. * s);
    }
    if pin.fort || pin.bastion {
        let center = town + vec2(16., 7.) * s;
        p.circle_filled(center, 9. * s, INK_DEEP);
        p.circle_stroke(center, 9. * s, (1., GOLD));
        let shield = [(-4., -4.), (4., -4.), (4., 1.), (0., 5.), (-4., 1.)]
            .into_iter()
            .map(|(x, y)| center + vec2(x, y) * s)
            .collect();
        p.add(Shape::convex_polygon(shield, team, (1., GOLD_BRIGHT)));
    }
}

pub(super) fn marker(p: &Painter, pin: &Pin, hover: bool) {
    let at = pin.at;
    let r = pin.radius;
    let selected = hover || pin.selected;
    let rim = if pin.moving {
        super::chart::MARCH
    } else if selected || pin.home || pin.source {
        GOLD_BRIGHT
    } else if pin.adjacent || pin.capital {
        GOLD
    } else {
        PARCHMENT
    };
    if selected || pin.source {
        p.circle_stroke(at, r + 3.7, (2.4, INK_DEEP));
        p.circle_stroke(at, r + 3.7, (1.4, rim));
    }
    if pin.owner.is_none() && !pin.fort && !pin.army && !pin.capital {
        let d = if selected { r.min(6.) } else { r };
        let fill = if pin.adjacent || selected {
            GOLD_BRIGHT
        } else {
            PARCHMENT
        };
        p.add(Shape::convex_polygon(
            vec![
                at + vec2(-d, 0.),
                at + vec2(0., -d),
                at + vec2(d, 0.),
                at + vec2(0., d),
            ],
            fill,
            Stroke::new(1.5, INK_DEEP),
        ));
        return;
    }
    p.circle_filled(at + vec2(0., 1.), r + 1.7, INK_DEEP);
    p.circle_filled(at, r, pin.owner.unwrap_or(INK));
    p.circle_stroke(at, r, (1.25, rim));
    if pin.capital {
        let mid = if pin.fort {
            at - vec2(0., r * 0.16)
        } else {
            at
        };
        crown(p, mid + vec2(0., 0.8), r * 0.76, INK_DEEP);
        crown(p, mid, r * 0.74, GOLD_BRIGHT);
    }
    if pin.army {
        let (base, h) = if pin.capital || pin.fort {
            (at + vec2(r * 0.7, -r * 0.25), r * 1.22)
        } else {
            (at + vec2(-r * 0.27, r * 0.58), r * 1.18)
        };
        let top = base - vec2(0., h);
        p.line_segment([base, top], (2.7, INK_DEEP));
        p.line_segment([base, top], (1.1, PARCHMENT));
        p.add(Shape::convex_polygon(
            vec![
                top,
                top + vec2(h * 0.76, h * 0.25),
                top + vec2(0., h * 0.55),
            ],
            if pin.home { GOLD_BRIGHT } else { PARCHMENT },
            Stroke::new(0.8, INK_DEEP),
        ));
    }
    if pin.fort {
        let mid = if pin.capital {
            at + vec2(0., r * 0.66)
        } else {
            at
        };
        let wide = r * 0.63;
        let unit = wide * 0.4;
        let wall = Rect::from_center_size(mid + vec2(0., unit / 2.), vec2(wide * 2., unit * 2.));
        p.rect_filled(wall.expand(1.), 0, INK_DEEP);
        p.rect_filled(wall, 0, PARCHMENT);
        for i in [-2., 0., 2.] {
            p.rect_filled(
                Rect::from_center_size(mid + vec2(i * unit, -unit), Vec2::splat(unit)),
                0,
                PARCHMENT,
            );
        }
        p.rect_filled(
            Rect::from_center_size(mid + vec2(0., unit), Vec2::splat(unit)),
            0,
            INK_DEEP,
        );
    }
}

pub(in crate::conquest) fn crown(p: &Painter, at: Pos2, r: f32, ink: Color32) {
    let a = at + vec2(-0.75 * r, 0.35 * r);
    let b = at + vec2(0.75 * r, 0.35 * r);
    for tip in [vec2(-r, -0.55 * r), vec2(0., -0.83 * r), vec2(r, -0.55 * r)] {
        p.add(Shape::convex_polygon(
            vec![a, b, at + tip],
            ink,
            Stroke::NONE,
        ));
    }
    let drop = vec2(0., 0.25 * r);
    p.line_segment([a + drop, b + drop], (1.2, ink));
}

pub(super) fn income_box(rect: Rect, rates: shared::ResourceBundle) -> Option<Rect> {
    let count = shared::ResourceType::ALL
        .iter()
        .filter(|&&kind| rates.get(kind) > 0)
        .count();
    let size = vec2(148. + 58. * count as f32, 36.);
    (count > 0 && rect.width() >= size.x + 166. && rect.height() >= 100.)
        .then(|| Rect::from_min_size(rect.left_bottom() + vec2(12., -48.), size))
}

pub(super) fn income_bar(
    ui: &mut egui::Ui,
    p: &Painter,
    rect: Rect,
    rates: shared::ResourceBundle,
    board: &Board,
    position: &Position,
    human: &EmpireId,
) {
    p.rect_filled(rect, 4, HUD);
    p.rect_stroke(rect, 4, (1., GOLD_DIM), StrokeKind::Inside);
    let left = rect.left_center();
    p.text(
        left + vec2(12., 0.),
        egui::Align2::LEFT_CENTER,
        "Battle income / min",
        FontId::proportional(14.),
        GOLD_BRIGHT,
    );
    let mut at = left + vec2(153., 0.);
    for kind in shared::ResourceType::ALL {
        let amount = rates.get(kind);
        if amount > 0 {
            theme::paint_resource_glyph_scaled(p, at, kind, 1.1);
            p.text(
                at + vec2(12., 0.),
                egui::Align2::LEFT_CENTER,
                format!("+{amount}"),
                FontId::proportional(14.),
                PARCHMENT,
            );
            at.x += 58.;
        }
    }
    ui.interact(rect, ui.id().with("province supplies"), Sense::hover())
        .on_hover_ui(|ui| {
            ui.strong("While you hold these provinces");
            for kind in shared::ResourceType::ALL {
                if rates.get(kind) > 0 {
                    let names = board
                        .provinces()
                        .iter()
                        .filter(|(id, province)| {
                            position.owner(id) == Some(human)
                                && province.good.yield_per_minute().0 == kind
                        })
                        .map(|(_, province)| province.name.as_str())
                        .collect::<Vec<_>>();
                    ui.label(format!(
                        "+{} {}/min  ·  {}",
                        rates.get(kind),
                        kind.word(),
                        names.join(", ")
                    ));
                }
            }
        });
}

pub(super) fn shield(p: &Painter, pin: &Pin, level: u8) {
    let at = if pin.detail > 0. {
        pin.at + vec2(if pin.army { 0. } else { 16. }, 8.) * pin.detail
    } else {
        pin.at
    };
    let outline = [(-9., -9.), (9., -9.), (9., 3.), (0., 12.), (-9., 3.)];
    p.add(Shape::convex_polygon(
        outline.into_iter().map(|(x, y)| at + vec2(x, y)).collect(),
        pin.owner.unwrap_or(GOLD_DIM).lerp_to_gamma(INK_DEEP, 0.63),
        (1.25, GOLD_BRIGHT),
    ));
    p.text(
        at - vec2(0., 1.),
        egui::Align2::CENTER_CENTER,
        level.to_string(),
        FontId::proportional(14.),
        Color32::WHITE,
    );
}

/// Small gilt silhouettes identify the sites even when their full name
/// and yield won't both fit on the chart.
pub(super) fn monument(p: &Painter, pin: &Pin, wonder: Landmark, hover: bool) {
    let at = pin.at;
    let r = pin.radius;
    let s = r / 14.;
    let point = |x, y| at + vec2(x, y) * s;
    let gold = if hover || pin.home || pin.selected {
        GOLD_BRIGHT
    } else {
        GOLD
    };
    p.circle_filled(at, r + 2., INK_DEEP);
    if pin.selected || hover {
        p.circle_stroke(at, r + 5., (1.5, GOLD_BRIGHT));
    }
    p.circle_stroke(at, r, (1.6, gold));
    p.circle_stroke(at, r - 2., (1.5, pin.owner.unwrap_or(GOLD_DIM)));
    let block = |x, y, w, h| {
        p.rect_filled(Rect::from_center_size(point(x, y), vec2(w, h) * s), 0, gold);
    };
    let roof = |x, y, w, h| {
        p.add(Shape::convex_polygon(
            vec![point(x - w, y), point(x, y - h), point(x + w, y)],
            gold,
            Stroke::NONE,
        ));
    };
    block(0., 6., 15., 1.5);
    match wonder {
        Landmark::Pharos => {
            block(0., 2., 7., 6.);
            block(0., -3., 4., 4.);
            block(0., -5., 7., 1.5);
            p.circle_filled(point(0., -8.), 1.6 * s, GOLD_BRIGHT);
        }
        Landmark::Persepolis | Landmark::Nalanda => {
            for x in [-6., 0., 6.] {
                block(x, 1., 2., 7.);
            }
            roof(0., -3., 9., 5.);
        }
        Landmark::Angkor | Landmark::Orkhon => {
            for x in [-5_f32, 0., 5.] {
                let top = if x == 0. { -5. } else { -1. };
                block(x, (top + 5.) / 2., 3., 5. - top);
                if wonder == Landmark::Angkor {
                    roof(x, top, 2., 4.);
                }
            }
        }
        Landmark::Zimbabwe => {
            block(0., 2., 15., 5.);
            for x in [-6., -2., 2., 6.] {
                block(x, -2., 2., 3.);
            }
        }
        Landmark::Carthage => {
            block(0., -2., 1., 11.);
            p.add(Shape::convex_polygon(
                vec![point(-7., 2.), point(-1.5, -7.), point(-1.5, 2.)],
                gold,
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![point(6., 2.), point(1.5, -4.), point(1.5, 2.)],
                gold,
                Stroke::NONE,
            ));
            block(0., 4., 12., 1.);
        }
        Landmark::MachuPicchu | Landmark::ChichenItza => {
            for i in 0..4 {
                block(0., 3.5 - 3. * i as f32, 15. - 3.2 * i as f32, 2.4);
            }
        }
    }
}

pub(super) fn wonders_bar(
    ui: &mut egui::Ui,
    p: &Painter,
    rect: Rect,
    board: &Board,
    position: &Position,
    human: &EmpireId,
) {
    p.rect_filled(rect, 4, HUD);
    p.rect_stroke(rect, 4, (1., GOLD_DIM), StrokeKind::Inside);
    let sites = || {
        board.provinces().iter().filter_map(|(id, province)| {
            Some((position.owner(id) == Some(human), province.wonder?))
        })
    };
    let count = sites().filter(|(ours, _)| *ours).count();
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("Wonders held   {count} / {}", sites().count()),
        FontId::proportional(15.),
        GOLD_BRIGHT,
    );
    ui.interact(rect, ui.id().with("held wonders"), Sense::hover())
        .on_hover_ui(|ui| {
            ui.strong("At the start of every battle");
            if count == 0 {
                ui.label("Capture a wonder province to gain its bonus.");
            }
            for (_, w) in sites().filter(|(ours, _)| *ours) {
                ui.label(format!("{}   {}", w.name(), w.bonus()));
            }
        });
}
