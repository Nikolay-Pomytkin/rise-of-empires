//! The hand is available from the atlas. Reserving a card previews it
//! against the selected battle. Only Fight or a free fort spends a card.
use super::*;

fn choice(world: &World, card: Card) -> (&'static str, Option<Order>) {
    let c = &world.run.as_ref().unwrap().campaign;
    if c.cards(card) == 0 {
        return ("None held", None);
    }
    if c.winner().is_some() || c.defeated() {
        return ("Campaign over", None);
    }
    let id = &world.selected;
    if card == Card::Engineers {
        if c.pending().is_some() || c.position.owner(id) != Some(&c.human) {
            return ("Select your land", None);
        }
        if c.fortified(id) {
            return ("Already fortified", None);
        }
        return ("Build fort", Some(Order::FreeFort));
    }
    if world.reserved == Some(card) {
        return ("Remove", Some(Order::Reserve(None)));
    }
    let Some(f) = world.routes.attacks.get(id) else {
        return ("Select a battle", None);
    };
    if f.battle.card.is_some() || (c.pending().is_some() && !f.battle.defending) {
        return ("Committed", None);
    }
    if !matches!(f.plan, Ok(Some(_))) {
        return ("No battle", None);
    }
    if card == Card::Fleet && f.battle.expedition.route != Route::Sea {
        return ("Sea routes only", None);
    }
    (
        if world.reserved.is_some() {
            "Swap in"
        } else {
            "Use in battle"
        },
        Some(Order::Reserve(Some(card))),
    )
}

fn emblem(p: &egui::Painter, at: egui::Pos2, card: Card, world: &World) {
    let tint = match card {
        Card::Reinforcements => Color32::from_rgb(112, 48, 39),
        Card::Provisions => Color32::from_rgb(62, 88, 54),
        Card::Engineers => Color32::from_rgb(90, 61, 38),
        Card::Fleet => Color32::from_rgb(30, 78, 101),
    };
    p.circle_filled(at, 34., INK_DEEP);
    p.circle_stroke(at, 34., (1., GOLD_DIM));
    p.circle_filled(at, 30., tint);
    p.circle_stroke(at, 30., (1., GOLD));
    if card == Card::Provisions {
        theme::paint_resource_glyph_scaled(p, at - vec2(10., 0.), shared::ResourceType::Food, 1.9);
        theme::paint_resource_glyph_scaled(p, at + vec2(11., 3.), shared::ResourceType::Wood, 1.65);
    } else if let Some(sheet) = world.atlas.pieces {
        let era = world.routes.era.clamp(1, 4);
        let slot = match card {
            Card::Reinforcements => 11 + usize::from(era),
            Card::Engineers => {
                if era < 3 {
                    3
                } else {
                    7 + usize::from(era)
                }
            }
            _ => 7,
        };
        atlas::piece(p, sheet, slot, at - vec2(0., 3.), 63.);
    } else {
        atlas::crown(p, at, 16., GOLD_BRIGHT);
    }
}

fn face(ui: &mut Ui, world: &World, card: Card, order: &mut Option<Order>) {
    let count = world.run.as_ref().unwrap().campaign.cards(card);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 225.), Sense::hover());
    let p = ui.painter();
    let active = world.reserved == Some(card);
    let ink = if active {
        GOLD_BRIGHT
    } else if count > 0 {
        GOLD
    } else {
        GOLD_DIM
    };
    p.rect_filled(r, 6, if active { BUTTON_HOVER } else { INK });
    p.rect_stroke(r, 6, (1.4, ink), StrokeKind::Inside);
    p.rect_stroke(r.shrink(4.), 4, (0.6, GOLD_DIM), StrokeKind::Inside);
    for corner in [r.left_top() + vec2(5., 5.), r.right_top() + vec2(-5., 5.)] {
        theme::paint_diamond(p, corner, 3., ink);
    }
    let badge = r.right_top() + vec2(-21., 22.);
    p.circle_filled(badge, 11., INK_DEEP);
    p.circle_stroke(badge, 11., (1., ink));
    p.text(
        badge,
        Align2::CENTER_CENTER,
        count.to_string(),
        FontId::proportional(14.),
        PARCHMENT,
    );
    emblem(p, r.center_top() + vec2(0., 48.), card, world);
    let text =
        theme::display_galley_within(ui, card.label(), 15., 0.1, GOLD_BRIGHT, r.width() - 15.);
    p.galley(
        r.center_top() + vec2(-text.size().x / 2., 89.),
        text,
        GOLD_BRIGHT,
    );
    let desc = p.layout(
        card.description().into(),
        FontId::proportional(14.),
        PARCHMENT,
        r.width() - 26.,
    );
    p.galley(
        r.center_top() + vec2(-desc.size().x / 2., 119.),
        desc,
        PARCHMENT,
    );
    let (label, action) = choice(world, card);
    let slot = Rect::from_center_size(
        r.center_bottom() - vec2(0., 32.),
        vec2(r.width() - 26., 36.),
    );
    let mut actions = child(ui, card.label(), slot);
    if button(&mut actions, label, action.is_some(), action.is_some()).clicked() {
        *order = action;
    }
}

pub(super) fn show(ctx: &egui::Context, world: &World) -> Option<Order> {
    let mut order = None;
    let screen = ctx.viewport_rect();
    let frame = egui::Frame::new()
        .fill(PLAQUE)
        .stroke((1., GOLD))
        .inner_margin(18);
    let result = egui::Modal::new("campaign cards".into()).frame(frame).show(ctx, |ui| {
        let width = (screen.width() - 64.).clamp(230., 864.);
        ui.set_width(width);
        ui.vertical_centered(|ui| {
            heading(ui, "Campaign cards", 23.);
            let province = &world.board.provinces()[&world.selected].name;
            note(ui, format!("Selected province  ·  {province}"), GOLD);
        });
        rule(ui);
        egui::ScrollArea::vertical()
            .max_height((screen.height() - 192.).max(115.))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let columns = if width >= 748. {4} else if width >= 386. {2} else {1};
                for row in Card::ALL.chunks(columns) {
                    ui.columns(columns, |cols| {
                        for (col, &card) in cols.iter_mut().zip(row) {
                            face(col, world, card, &mut order);
                        }
                    });
                }
                ui.add_space(7.);
                let hint = "Earn a card on your first direct capture of each province. Spend one when you fight. Engineers build a fort immediately.";
                note(ui, hint, MUTED);
            });
        rule(ui);
        ui.vertical_centered(|ui| {
            ui.set_max_width(164.);
            if button(ui, "Back", false, true).clicked() {
                order = Some(Order::Cards);
            }
        });
    });
    if result.backdrop_response.clicked() {
        return Some(Order::Cards);
    }
    order
}
