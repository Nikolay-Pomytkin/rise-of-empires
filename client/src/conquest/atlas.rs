//! Conquest's political atlas. Map coordinates live in the artwork, never in the rules.
mod chart;
mod playback;
mod symbols;
pub(super) use playback::Playback;

use bevy_egui::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use shared::EmpireId;
use sim::conquest::{Board, Landmark, Position};

use super::{routes::Routes, Order, Pick};
use crate::ui::theme::{self, palette::*};
use chart::{region, world};

const WORLD: Vec2 = vec2(1440., 612.);
const MAX_ZOOM: f32 = 8.;

pub(super) use symbols::{crown, piece};
pub(super) fn color(empire: &EmpireId) -> Color32 {
    match empire.0.as_str() {
        "british" => Color32::from_rgb(213, 53, 52),
        "french" => Color32::from_rgb(39, 104, 222),
        "spanish" => Color32::from_rgb(232, 143, 23),
        "romans" => Color32::from_rgb(165, 55, 183),
        "greeks" => Color32::from_rgb(13, 164, 167),
        "russians" => Color32::from_rgb(65, 152, 50),
        "chinese" => Color32::from_rgb(223, 85, 27),
        "koreans" => Color32::from_rgb(89, 75, 198),
        "japanese" => Color32::from_rgb(228, 126, 160),
        _ => PARCHMENT_DIM,
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Layer {
    #[default]
    Rewards,
    Orders,
    Wonders,
}

#[derive(Default)]
pub(super) struct Atlas {
    view: View,
    // Only a press on a friendly piece can turn a map drag into an order preview.
    pressed_army: Option<&'static str>,
    // Wonders is a world overview. Keep the local camera until the player
    // deliberately navigates the overview or a new turn moves the focus.
    return_view: Option<View>,
    pub(super) layer: Layer,
    chart: chart::Cache,
    highlight: chart::Cache,
    pub(super) relief: Option<egui::TextureId>,
    pub(super) pieces: Option<egui::TextureId>,
}

#[derive(Clone, Copy)]
struct View {
    center: Pos2,
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            center: (WORLD / 2.).to_pos2(),
            zoom: 1.,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Projection {
    rect: Rect,
    center: Pos2,
    scale: f32,
}

impl View {
    fn projection(self, rect: Rect) -> Projection {
        let fit = ((rect.width() - 24.) / WORLD.x).min((rect.height() - 24.) / WORLD.y);
        Projection {
            rect,
            center: self.center,
            scale: self.zoom * fit.max(0.01),
        }
    }

    fn constrain(&mut self, rect: Rect) {
        let half = (rect.size() * 0.5 / self.projection(rect).scale).min(WORLD * 0.5);
        self.center = self.center.clamp(half.to_pos2(), (WORLD - half).to_pos2());
    }

    fn zoom_at(&mut self, rect: Rect, pointer: Pos2, factor: f32) {
        let before = self.projection(rect);
        self.zoom = (self.zoom * factor).clamp(1., MAX_ZOOM);
        self.center += before.inverse(pointer) - self.projection(rect).inverse(pointer);
        self.constrain(rect);
    }
}

impl Projection {
    fn project(self, at: Pos2) -> Pos2 {
        self.rect.center() + (at - self.center) * self.scale
    }

    fn inverse(self, at: Pos2) -> Pos2 {
        self.center + (at - self.rect.center()) / self.scale
    }
}

struct Pin {
    region: &'static chart::Region,
    at: Pos2,
    radius: f32,
    owner: Option<Color32>,
    home: bool,
    adjacent: bool,
    source: bool,
    selected: bool,
    capital: bool,
    army: bool,
    fort: bool,
    captured: bool,
    moving: bool,
    // Scale relative to the reference miniature. Zero uses a compact pin.
    detail: f32,
    town: usize,
    bastion: bool,
    goods: bool,
    wonder: Option<Landmark>,
    strength: Option<u8>,
    prize: Option<sim::conquest::Card>,
}

impl Pin {
    fn bounds(&self) -> Rect {
        if self.detail > 0. {
            let span = if self.army { 54. } else { 34. };
            Rect::from_min_max(
                self.at - vec2(span, 49.) * self.detail,
                self.at + vec2(span, 23.) * self.detail,
            )
        } else {
            Rect::from_center_size(self.at, Vec2::splat(2. * self.radius))
        }
    }

    fn important(&self) -> bool {
        self.selected || self.source || self.adjacent || self.home
    }

    fn hit_piece(&self, point: Pos2) -> bool {
        self.at.distance(point) <= (self.radius + 3.).max(10.) || self.bounds().contains(point)
    }

    fn rider(&self) -> Pos2 {
        self.at + vec2(23., -8.) * self.detail
    }

    fn hit_army(&self, point: Pos2) -> bool {
        self.home
            && self.army
            && self.wonder.is_none()
            && if self.detail > 0. {
                // Include the team-coloured base just below the rider.
                Rect::from_center_size(
                    self.rider() + vec2(0., 3.) * self.detail,
                    vec2(46., 52.) * self.detail + Vec2::splat(6.),
                )
                .contains(point)
            } else {
                self.hit_piece(point)
            }
    }
}

/// One camera for an entire campaign. The parent owns selection and turn state.
impl Atlas {
    fn change_layer(&mut self, layer: Layer) {
        if self.layer == layer {
            return;
        }
        if layer == Layer::Wonders {
            self.return_view = Some(std::mem::take(&mut self.view));
        } else if let Some(view) = self.return_view.take() {
            self.view = view;
        }
        self.layer = layer;
    }

    pub(super) fn camera(&self) -> [f32; 3] {
        [self.view.center.x, self.view.center.y, self.view.zoom]
    }

    // Chart coordinates are independent of the saved window size. The
    // normal bounds check in show adapts them to the new viewport.
    pub(super) fn restore_camera(&mut self, [x, y, zoom]: [f32; 3]) {
        if (0.0..=WORLD.x).contains(&x)
            && (0.0..=WORLD.y).contains(&y)
            && (1.0..=MAX_ZOOM).contains(&zoom)
        {
            self.return_view = None;
            self.view = View {
                center: pos2(x, y),
                zoom,
            };
        }
    }

    pub(super) fn focus(&mut self, province: &str) {
        self.pressed_army = None;
        if let Some(region) = region(province) {
            self.return_view = None;
            self.view.center = region.pin;
            self.view.zoom = 5.3;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        board: &Board,
        position: &Position,
        human: &EmpireId,
        source: Option<&str>,
        selected: Option<&str>,
        options: &Routes,
        fortified: impl Fn(&str) -> bool,
        instant_turns: bool,
        replay: Option<&playback::Frame>,
    ) -> Option<Order> {
        if rect.width() < 40. || rect.height() < 40. {
            return None;
        }
        let p = ui.painter().with_clip_rect(rect);
        let nav = controls(rect);
        let layer = options.supplies.map(|_| self.layer);
        let wonders = layer == Some(Layer::Wonders);
        let layers = Rect::from_min_size(nav.left_top() - vec2(272., 0.), vec2(264., 36.));
        let can_switch = layer.is_some() && layers.left() > rect.left() + 8.;
        let income = options
            .supplies
            .and_then(|rates| {
                if wonders {
                    Some(Rect::from_min_size(
                        rect.left_bottom() + vec2(12., -48.),
                        vec2(170., 36.),
                    ))
                } else {
                    symbols::income_box(rect, rates)
                }
            })
            .filter(|r| r.right() + 8. < layers.left());
        let reserved = if can_switch { nav.union(layers) } else { nav };
        let map = ui.interact(rect, ui.id().with("atlas"), Sense::click_and_drag());
        let can_pick = map.enabled() && layer.is_some() && !options.pending && replay.is_none();
        let pressed = can_pick
            && map.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_pressed());
        let released = map.drag_stopped_by(egui::PointerButton::Primary);
        if !can_pick || pressed || !(map.is_pointer_button_down_on() || released || map.clicked()) {
            self.pressed_army = None;
        }
        let army_drag = self.pressed_army.is_some() && self.pressed_army == source;
        let pointer = map
            .hover_pos()
            .or_else(|| {
                if released && army_drag {
                    map.interact_pointer_pos()
                } else {
                    None
                }
            })
            .filter(|pt| replay.is_none() && rect.contains(*pt))
            .filter(|pt| !reserved.contains(*pt) && !income.is_some_and(|r| r.contains(*pt)));
        if let Some(pt) = pointer {
            let factor = ui.input(|i| (i.smooth_scroll_delta().y * 0.0035).exp() * i.zoom_delta());
            if factor != 1. {
                self.return_view = None;
                self.view.zoom_at(rect, pt, factor);
            }
        }
        if replay.is_none() && map.dragged() && !army_drag {
            self.view.center -= map.drag_delta() / self.view.projection(rect).scale;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        self.view.constrain(rect);
        let projection = replay.map_or_else(
            || self.view.projection(rect),
            |f| f.view(self.view, rect).projection(rect),
        );

        let era = options.era.clamp(1, 4);
        let detail = if self.pieces.is_some() && projection.scale >= 2.05 {
            (projection.scale / 4.6).min(1.24)
        } else {
            0.
        };
        let pins: Vec<_> = world()
            .iter()
            .map(|r| {
                let id = r.id.as_str();
                let owner = position.owner(id);
                let capital = position.capital_of(id).is_some();
                let army = position.has_army(id) && !replay.is_some_and(|f| f.marching(id));
                let fort = fortified(id);
                let adjacent = options.reaches(id);
                let bastion = owner.is_none()
                    && board.provinces()[id].neutral == sim::conquest::Neutral::Stronghold;
                let town = symbols::settlement(owner, era, bastion || (fort && !capital));
                let major = army || capital || fort || selected == Some(id) || source == Some(id);
                let wonder = board.provinces()[id].wonder.filter(|_| wonders);
                Pin {
                    region: r,
                    at: projection.project(r.pin),
                    radius: if wonder.is_some() {
                        (10. * projection.scale).clamp(11., 18.)
                    } else if major {
                        (9. * projection.scale).clamp(5., 12.)
                    } else if adjacent {
                        5.
                    } else {
                        3.4
                    },
                    owner: owner.map(color),
                    home: owner == Some(human),
                    adjacent,
                    source: source == Some(id),
                    selected: selected == Some(id),
                    capital,
                    army,
                    fort,
                    town,
                    captured: capital && position.capital_of(id) != owner,
                    moving: options.moves.contains_key(id),
                    bastion,
                    goods: layer == Some(Layer::Rewards),
                    wonder,
                    strength: options
                        .strengths
                        .get(id)
                        .copied()
                        .filter(|s| *s > 0 && layer == Some(Layer::Orders)),
                    prize: options.prizes.get(id).copied(),
                    detail: if !wonders && (owner.is_some() || bastion) {
                        detail
                    } else {
                        0.
                    },
                }
            })
            .collect();

        // Keep hit targets stable while hovering. Hover only changes paint and can add
        // a callout for an otherwise unlabelled pin.
        let labels = symbols::layout(ui, board, &pins, rect, reserved, income, projection.scale);
        let hover = pointer
            .filter(|_| !map.dragged() || army_drag)
            .and_then(|pt| {
                labels
                    .iter()
                    .find(|label| label.rect.contains(pt))
                    .map(|label| label.index)
                    .or_else(|| hit(projection, &pins, pt))
            });
        if army_drag {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        } else if pointer.is_some() && !map.dragged() && self.view.zoom > 1. {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        chart::sea(ui, &p, projection, self.relief);
        self.chart
            .paint(&p, projection, &pins, hover, self.relief.is_some(), replay);
        if replay.is_none() {
            self.highlight.wash(
                &p,
                projection,
                &pins,
                hover,
                (!instant_turns).then(|| map.id.with("wash")),
            );
        }
        // A province picked for inspection must never pin a stale hover preview.
        let target = if options.pending {
            selected
        } else {
            hover
                .filter(|&i| pins[i].adjacent)
                .map(|i| pins[i].region.id.as_str())
        };
        if let Some(frame) = replay {
            frame.route(&p, projection, board);
        } else if let Some(target) = target {
            chart::orders(&p, projection, board, options, target, self.pieces);
        }
        for label in &labels {
            label.leader(&p, &pins[label.index]);
        }
        for (i, pin) in pins.iter().enumerate() {
            if rect.intersects(pin.bounds()) {
                if let Some(wonder) = pin.wonder {
                    symbols::monument(&p, pin, wonder, hover == Some(i));
                } else if let Some(sheet) = self.pieces.filter(|_| pin.detail > 0.) {
                    symbols::miniature(&p, pin, sheet, era, hover == Some(i));
                } else {
                    symbols::marker(&p, pin, hover == Some(i));
                }
                if let Some(level) = pin.strength {
                    symbols::shield(&p, pin, level);
                }
            }
        }
        for label in &labels {
            label.paint(&p, &pins[label.index], hover == Some(label.index));
        }
        if let Some(index) = hover {
            let pin = &pins[index];
            let id = &pin.region.id;
            let province = &board.provinces()[id];
            if options.supplies.is_some() {
                let good = province.good;
                let (kind, rate) = good.yield_per_minute();
                let perk = sim::conquest::reward(id);
                let mut info = format!(
                    "{}  ·  {}\n+{} {}/min in battle while held\n{}  ·  {}",
                    province.name,
                    good.name(),
                    rate,
                    kind.word(),
                    perk.label(),
                    perk.description()
                );
                if pin.adjacent {
                    info.push_str(&format!("\n{}", symbols::objective(pin, province.neutral)));
                }
                if let Some(&level) = options.strengths.get(id).filter(|&&n| n > 0) {
                    info.push_str(&format!(
                        "\n\nProvince strength {level} / {}\n{}",
                        sim::conquest::MAX_STRENGTH,
                        super::garrison(level, options.age)
                    ));
                }
                if let Some(w) = province.wonder {
                    info.push_str(&format!(
                        "\n\n{}  ·  World wonder\n{} at the start of every battle while held",
                        w.name(),
                        w.bonus()
                    ));
                }
                if let Some(card) = pin.prize {
                    info.push_str(&format!(
                        "\n\nCapture once for {}\n{}",
                        card.label(),
                        card.description()
                    ));
                }
                map.clone().on_hover_text_at_pointer(info);
            } else if !labels.iter().any(|l| l.index == index) {
                map.clone().on_hover_text_at_pointer(&province.name);
            }
        }
        if can_switch {
            p.rect_filled(layers, 4, INK_DEEP);
            p.rect_stroke(layers, 4, (1., GOLD_DIM), StrokeKind::Inside);
            let mut selected = self.layer;
            crate::ui::crown::segments(
                ui,
                layers.shrink(3.),
                &[
                    (
                        Layer::Wonders,
                        "Wonders",
                        "Locate wonders and see who holds them.",
                    ),
                    (Layer::Rewards, "Rewards", "Show province income and cards."),
                    (
                        Layer::Orders,
                        "Orders",
                        "Inspect moves, attacks and defenses.",
                    ),
                ],
                &mut selected,
                true,
            );
            if self.layer != selected {
                self.change_layer(selected);
                ui.ctx().request_repaint();
            }
        }
        if let (Some(bounds), Some(rates)) = (income, options.supplies) {
            if wonders {
                symbols::wonders_bar(ui, &p, bounds, board, position, human);
            } else {
                symbols::income_bar(ui, &p, bounds, rates, board, position, human);
            }
        }

        if let Some(frame) = replay {
            frame.piece(&p, projection, board, self.pieces, era);
        } else {
            self.navigation(ui, &p, rect, nav, position, human);
        }
        p.rect_stroke(rect, 2, Stroke::new(1., GOLD_DIM), StrokeKind::Inside);
        if released && army_drag {
            self.pressed_army = None;
            return target.map(|id| Order::Select(id.to_owned(), Pick::Province));
        }
        let clicked = map.clicked() && self.pressed_army.take().is_none();
        if pressed || clicked {
            let pin = &pins[hover?];
            if can_pick && pin.hit_army(pointer?) {
                // Select on press so the ordinary order queue has built the
                // forecasts by the first frame of a drag.
                self.pressed_army = pressed.then_some(pin.region.id.as_str());
                return Some(Order::Select(pin.region.id.clone(), Pick::Army));
            }
            if clicked {
                return Some(Order::Select(pin.region.id.clone(), Pick::Province));
            }
        }
        None
    }

    fn navigation(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        nav: Rect,
        position: &Position,
        human: &EmpireId,
    ) {
        if !nav.is_positive() {
            return;
        }
        p.rect_filled(nav, 4, INK_DEEP);
        p.rect_stroke(nav, 4, Stroke::new(1., GOLD_DIM), StrokeKind::Inside);
        let labels = [
            "Zoom out",
            "Zoom in",
            "Show the whole world",
            "Go to your capital",
        ];
        for (i, label) in labels.into_iter().enumerate() {
            let cell =
                Rect::from_min_size(nav.min + vec2(2. + i as f32 * 32., 2.), Vec2::splat(32.));
            let button = ui
                .interact(cell, ui.id().with(("atlas-control", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(label);
            let center = cell.center();
            let ink = if button.hovered() {
                p.rect_filled(cell, 2, INK);
                GOLD_BRIGHT
            } else {
                GOLD
            };
            match i {
                0 | 1 => {
                    p.line_segment([center - vec2(6., 0.), center + vec2(6., 0.)], (1.7, ink));
                    if i == 1 {
                        p.line_segment([center - vec2(0., 6.), center + vec2(0., 6.)], (1.7, ink));
                    }
                }
                2 => theme::paint_compass_rose(p, center, 10., 0.),
                _ => symbols::crown(p, center, 9., ink),
            };
            if button.clicked() {
                self.return_view = None;
                match i {
                    0 => self.view.zoom_at(rect, rect.center(), 1. / 1.5),
                    1 => self.view.zoom_at(rect, rect.center(), 1.5),
                    2 => self.view = View::default(),
                    _ => {
                        if let Some(home) = world()
                            .iter()
                            .find(|r| position.capital_of(&r.id) == Some(human))
                        {
                            self.focus(&home.id);
                        }
                    }
                }
                ui.ctx().request_repaint();
            }
        }
    }
}

fn controls(rect: Rect) -> Rect {
    if rect.width() < 144. || rect.height() < 48. {
        Rect::NOTHING
    } else {
        Rect::from_min_size(rect.max - vec2(144., 48.), vec2(132., 36.))
    }
}

fn hit(proj: Projection, pins: &[Pin], point: Pos2) -> Option<usize> {
    let closest = pins
        .iter()
        .enumerate()
        .filter(|(_, pin)| pin.hit_piece(point))
        .min_by(|(_, a), (_, b)| a.at.distance_sq(point).total_cmp(&b.at.distance_sq(point)));
    closest.map(|(i, _)| i).or_else(|| {
        let at = proj.inverse(point);
        pins.iter().position(|pin| pin.region.contains(at))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use egui::{Event, Modifiers, PointerButton};

    #[test]
    fn every_playable_province_has_one_pin_inside_its_own_land() {
        let board = Board::world(&sim::load_empire_data()).unwrap();
        let ids: BTreeSet<_> = world().iter().map(|r| &r.id).collect();
        assert_eq!(ids.len(), world().len());
        assert_eq!(ids, board.provinces().keys().collect());
        for r in world() {
            assert!(r.contains(r.pin), "{} pin must be on land", r.id);
            assert_eq!(
                world().iter().filter(|other| other.contains(r.pin)).count(),
                1,
                "{}",
                r.id
            );
        }
        assert!(!world().iter().any(|r| r.contains(pos2(150., 362.))));
    }

    #[test]
    fn wheel_keeps_the_point_under_the_pointer_and_panning_is_bounded() {
        let rect = Rect::from_min_size(pos2(100., 20.), vec2(850., 500.));
        let mut view = View::default();
        let cursor = pos2(590., 236.);
        let pt = view.projection(rect).inverse(cursor);
        view.zoom_at(rect, cursor, 2.4);
        assert!(view.projection(rect).project(pt).distance(cursor) < 0.001);
        view.center = pos2(-500., 5000.);
        view.constrain(rect);
        let projection = view.projection(rect);
        assert!(projection.inverse(rect.min).x.abs() < 0.001);
        assert!((projection.inverse(rect.max).y - WORLD.y).abs() < 0.001);
        view.zoom_at(rect, rect.center(), 0.01);
        assert_eq!(view.center, View::default().center);
    }

    #[test]
    fn only_an_army_press_previews_one_curved_route_under_the_pointer() {
        use crate::conquest::World;
        let mut game = World::new(&sim::load_empire_data(), Vec::new()).unwrap();
        let ruler = game
            .new_game
            .rulers
            .iter()
            .position(|r| r.empire.0 == "russians")
            .unwrap();
        game.choose(ruler);
        game.play(Order::Start).unwrap();
        game.atlas.pieces = Some(egui::TextureId::User(1));
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::fonts());
        game.atlas.relief=Some(egui::TextureId::User(2));
        game.atlas.view.zoom=4.22;
        let tick=std::cell::Cell::new(0usize);
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1584., 784.));
        let projection = game.atlas.view.projection(rect);
        let at = |id| projection.project(region(id).unwrap().pin);
        let from = at("russia");
        let detail = projection.scale / 4.6;
        let town = from + vec2(-16., -3.) * detail;
        let rider = from + vec2(23., -8.) * detail;
        let north = at("siberia");
        let danube = at("danube");
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let frame = |game: &mut World, events, expected: Option<Pos2>| {
            let mut order = None;
            let c = &game.run.as_ref().unwrap().campaign;
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    order = game.atlas.show(
                        ui,
                        rect,
                        &game.board,
                        &c.position,
                        &c.human,
                        game.source.as_deref(),
                        Some(&game.selected),
                        &game.routes,
                        |id| c.fortified(id),
                        false,
                        None,
                    );
                },
            );
            // Each route has one continuous dark stroke beneath its ink.
            let routes: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Path(path) if path.stroke.width > 4. && path.points.len() > 10 => {
                        Some(&path.points)
                    }
                    _ => None,
                })
                .collect();
            if let Some(to) = expected {
                assert_eq!(routes.len(), 1);
                let points = routes[0];
                assert!(points[0].distance(from) < 0.01);
                assert!(points.last().unwrap().distance(to) < 0.01);
                assert!(points[points.len() / 2].distance(from.lerp(to, 0.5)) > 5.);
            } else {
                assert!(routes.is_empty());
            }
                        {
                use std::io::Write;
                let no = tick.get();
                tick.set(no+1);
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out");
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("map{no:02}.txt"))).unwrap());
                let id = |t| match t {
                    egui::TextureId::Managed(n) => n as u32,
                    egui::TextureId::User(n) => 10000 + n as u32,
                };
                for (texture, patches) in &output.textures_delta.set {
                    for patch in patches {
                        let egui::ImageData::Color(image) = &patch.image;
                        let [x,y]=patch.pos.unwrap_or([0,0]);
                        let [w,h]=image.size;
                        for i in [1,id(*texture),x as u32,y as u32,w as u32,h as u32] { file.write_all(&i.to_le_bytes()).unwrap() }
                        for pixel in &image.pixels { file.write_all(&pixel.to_array()).unwrap(); }
                    }
                }
                if matches!(no,0|7|8|9|10|13|14|17|20) {
                    for c in ctx.tessellate(output.shapes.clone(),output.pixels_per_point) {
                        if let egui::epaint::Primitive::Mesh(m) = c.primitive {
                            for i in [2,id(m.texture_id),m.vertices.len() as u32,m.indices.len() as u32]{ file.write_all(&i.to_le_bytes()).unwrap() }
                            let cr = c.clip_rect;
                            for x in [cr.min.x,cr.min.y,cr.max.x,cr.max.y] {file.write_all(&x.to_le_bytes()).unwrap();}
                            for v in m.vertices {
                                for x in [v.pos.x,v.pos.y,v.uv.x,v.uv.y] {file.write_all(&x.to_le_bytes()).unwrap();}
                                file.write_all(&v.color.to_array()).unwrap();
                            }
                            for x in m.indices {file.write_all(&x.to_le_bytes()).unwrap();}
                        }
                    }
                }
            }

            output.drop_without_applying_deltas();
            if let Some(Order::Select(id, pick)) = order {
                game.select(id, pick);
            }
        };
        frame(&mut game, vec![], None);
        frame(&mut game, vec![Event::PointerMoved(north)], None);
        frame(&mut game, vec![Event::PointerMoved(town)], None);
        frame(&mut game, vec![button(town, true)], None);
        frame(&mut game, vec![button(town, false)], None);
        assert!(game.source.is_none());
        frame(&mut game, vec![Event::PointerMoved(rider)], None);
        frame(&mut game, vec![button(rider, true)], None);
        frame(&mut game, vec![button(rider, false)], None);
        assert_eq!(game.source.as_deref(), Some("russia"));
        frame(&mut game, vec![Event::PointerMoved(north)], Some(north));
        frame(&mut game, vec![Event::PointerMoved(at("rhine"))], None);
        frame(&mut game, vec![Event::PointerMoved(danube)], Some(danube));
        frame(&mut game, vec![button(danube, true)], Some(danube));
        frame(&mut game, vec![button(danube, false)], Some(danube));
        assert_eq!(game.selected, "danube");
        frame(&mut game, vec![Event::PointerGone], None);

        // Dropping the piece only inspects the order. Dragging the town pans.
        let camera = game.atlas.camera();
        frame(&mut game, vec![Event::PointerMoved(rider)], None);
        frame(&mut game, vec![button(rider, true)], None);
        frame(&mut game, vec![Event::PointerMoved(north)], Some(north));
        frame(&mut game, vec![button(north, false)], Some(north));
        assert_eq!(game.selected, "siberia");
        assert!(!game.run.as_ref().unwrap().campaign.attack_used());
        assert_eq!(game.atlas.camera(), camera);
        frame(&mut game, vec![Event::PointerMoved(town)], None);
        frame(&mut game, vec![button(town, true)], None);
        frame(&mut game, vec![Event::PointerMoved(north)], None);
        assert_ne!(game.atlas.camera(), camera);
    }

    #[test]
    fn world_and_regional_views_accept_real_clicks_without_label_collisions() {
        let ctx = egui::Context::default();
        let board = Board::world(&sim::load_empire_data()).unwrap();
        let position = Position::new(&board, sim::conquest::Starts::Historical, 1);
        let human = EmpireId("french".into());
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(850., 500.));
        let mut atlas = Atlas::default();
        let frame = |atlas: &mut Atlas, events| {
            let mut picked = None;
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    picked = atlas.show(
                        ui,
                        rect,
                        &board,
                        &position,
                        &human,
                        Some("gaul"),
                        Some("italy"),
                        &Routes::default(),
                        |id| id == "rhine",
                        false,
                        None,
                    );
                },
            );
            let mut captions = Vec::new();
            for entry in &output.shapes {
                if let egui::Shape::Text(text) = &entry.shape {
                    if board
                        .provinces()
                        .values()
                        .any(|p| p.name == text.galley.text())
                    {
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        assert!(rect.contains_rect(bounds));
                        assert!(!controls(rect).intersects(bounds));
                        assert!(captions.iter().all(|prev| !bounds.intersects(*prev)));
                        captions.push(bounds);
                    }
                }
            }
            assert!(captions.len() >= 2);
            output.drop_without_applying_deltas();
            picked
        };
        let click = |atlas: &mut Atlas, pos| {
            let button = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            frame(atlas, vec![Event::PointerMoved(pos)]);
            frame(atlas, vec![button(true)]);
            frame(atlas, vec![button(false)])
        };
        frame(&mut atlas, vec![]);
        for id in ["gaul", "italy", "rhine", "korea", "japan"] {
            let pt = atlas.view.projection(rect).project(region(id).unwrap().pin);
            assert_eq!(
                click(&mut atlas, pt),
                Some(Order::Select(id.into(), Pick::Province))
            );
        }
        assert!(click(&mut atlas, pos2(40., 300.)).is_none());
        let center = controls(rect).min + vec2(114., 18.);
        assert!(click(&mut atlas, center).is_none());
        assert!(atlas.view.zoom > 1.);
        frame(&mut atlas, vec![]);
        let at = atlas
            .view
            .projection(rect)
            .project(region("gaul").unwrap().pin);
        assert_eq!(
            click(&mut atlas, at),
            Some(Order::Select("gaul".into(), Pick::Province))
        );
        assert!(click(&mut atlas, center - vec2(32., 0.)).is_none());
        assert_eq!(atlas.view.zoom, 1.);
    }
}
