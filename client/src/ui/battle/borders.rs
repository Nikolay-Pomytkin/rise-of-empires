//! How the borders moved: the whole match on one map, opened from the
//! end-of-match screen ([`super::finale`]). It plays by itself in
//! [`LENGTH`] seconds at the most, however long the match was, hurrying
//! through the minutes in which nothing happened, and the line under it goes
//! to any moment. What befell the cities is told beside it.
//!
//! The land is worked out again from the claims of the moment
//! (`crate::chronicle`), as the match itself does it.

use std::collections::BTreeMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::{Assets, Handle, Image, Vec2};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Key, Painter, Pos2, Rect, Sense, Shape, Stroke,
    TextureId, Ui,
};
use shared::{Claim, EntityId, GameMap, PlayerId, Territory};

use super::capitalised;
use crate::chronicle::{Chronicle, Event, What};
use crate::render::{contours, Contour};
use crate::ui::{
    graphs::clock,
    guide_card::{MUTED, PALE, TEXT},
    minimap::{paint_map_layer, Diamond},
    play_menu::frame,
    replay_bar::{paint_mark, Mark},
    theme::{self, palette},
};

/// Seconds the whole match takes to play, if something happens all the time.
const LENGTH: f64 = 24.0;
/// How many times faster it plays while nothing befalls any city.
const HURRY: f64 = 4.0;
/// Seconds a city's name stays on the map after something befell it.
const NAMED: f64 = 1.8;
/// Tiles between two texels of the land's colours. The borders are drawn as
/// lines over their edges.
const COARSE: usize = 2;
/// How strongly the land is coloured, and the water inside a border.
const ON_LAND: u8 = 128;
const AT_SEA: u8 = 52;

const TITLE: &str = "How the Borders Moved";

/// Something that befell a city, as it is told.
struct Told {
    event: Event,
    /// Whose mark it leaves on the line, if a city changed hands.
    taker: Option<PlayerId>,
    city: String,
    line: String,
    ink: Color32,
}

/// The borders after so many of the chronicle's changes.
struct Land {
    changes: usize,
    cities: Vec<Claim>,
    borders: Vec<Contour>,
    /// How many tiles of dry land each player holds, by id. What is
    /// nobody's comes first.
    held: Vec<u32>,
}

impl Land {
    /// `player`'s share of the settled land, 0..1: the land that is anyone's,
    /// as a match won by land counts it.
    fn share(&self, player: PlayerId) -> f32 {
        let settled: u32 = self.held.iter().skip(1).sum();
        let held = self.held.get(usize::from(player.0)).copied();
        held.unwrap_or(0) as f32 / settled.max(1) as f32
    }
}

pub(super) struct Story {
    /// The first tick the borders are known at, and the match's last.
    from: u64,
    to: u64,
    tick_rate: u32,
    /// The moment shown, in ticks.
    at: f64,
    playing: bool,
    /// The line under the map is being dragged: it waits there.
    held: bool,
    told: Vec<Told>,
    /// Everyone who ever held land, the player first.
    players: Vec<(PlayerId, String)>,
    land: Option<Land>,
    picture: Option<Handle<Image>>,
}

impl Story {
    /// From the first of `chronicle`'s borders to `end`, playing. `name`
    /// names an empire ("the Franks") and `city` a city.
    pub fn new(
        chronicle: &Chronicle,
        end: u64,
        tick_rate: u32,
        me: PlayerId,
        name: impl Fn(PlayerId) -> String,
        city: impl Fn(EntityId) -> Option<String>,
    ) -> Self {
        let from = chronicle.begins().unwrap_or(0);
        let told = chronicle.events().into_iter().map(|event| {
            let city = city(event.city).unwrap_or_else(|| "A city".to_owned());
            Told {
                event,
                taker: match event.what {
                    What::Taken { by, .. } => Some(by),
                    _ => None,
                },
                line: line(event.what, &city, me, &name),
                ink: ink(event.what, me),
                city,
            }
        });
        let mut players: Vec<_> = chronicle.players().into_iter().collect();
        players.sort_by_key(|player| (*player != me, *player));
        let shown = |player| match player {
            _ if player == me => "You".to_owned(),
            _ => capitalised(&name(player)),
        };
        Self {
            from,
            to: end.max(from + 1),
            tick_rate: tick_rate.max(1),
            at: from as f64,
            playing: true,
            held: false,
            told: told.collect(),
            players: players.into_iter().map(|p| (p, shown(p))).collect(),
            land: None,
            picture: None,
        }
    }

    /// Hold it at this share of the way through, for a review picture.
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
    pub fn hold_at(mut self, share: f64) -> Self {
        self.playing = false;
        self.go(self.from as f64 + share * (self.to - self.from) as f64);
        self
    }

    /// Ticks of the match in a second of playing it.
    fn pace(&self) -> f64 {
        (self.to - self.from) as f64 / LENGTH
    }

    fn over(&self) -> bool {
        self.at >= self.to as f64
    }

    /// Whether nothing befalls a city in the next second, and what last did
    /// has had its time on the map.
    fn quiet(&self) -> bool {
        let near = self.at - NAMED * self.pace()..self.at + self.pace();
        let mut ticks = self.told.iter().map(|told| told.event.tick as f64);
        !ticks.any(|tick| near.contains(&tick))
    }

    /// Play on for so many `seconds`.
    fn advance(&mut self, seconds: f64) {
        if self.playing && !self.held {
            let hurry = if self.quiet() { HURRY } else { 1. };
            self.go(self.at + seconds * self.pace() * hurry);
            self.playing = !self.over();
        }
    }

    /// To a moment, in ticks.
    fn go(&mut self, at: f64) {
        self.at = at.clamp(self.from as f64, self.to as f64);
    }

    /// Play, or hold it, or once it is over play it again.
    fn toggle(&mut self) {
        if self.over() {
            self.at = self.from as f64;
            self.playing = true;
        } else {
            self.playing = !self.playing;
        }
    }

    /// Bring the borders to the moment shown, `seconds` after the last look.
    /// The picture of the land.
    pub fn follow(
        &mut self,
        seconds: f32,
        chronicle: &Chronicle,
        map: &GameMap,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        // A slow frame holds it up rather than leaping over what happened.
        self.advance(f64::from(seconds.min(0.1)));
        let changes = chronicle.changes_by(self.at as u64);
        let shown = self.land.as_ref().map(|land| land.changes);
        if let (Some(picture), true) = (&self.picture, shown == Some(changes)) {
            return picture.clone();
        }
        let territory = Territory::compute(map.half(), &chronicle.claims(changes));
        let land = land_picture(&territory, map);
        // Always the same image: a new one would be a frame late.
        let picture = match &self.picture {
            Some(picture) => {
                if let Some(mut image) = images.get_mut(picture) {
                    *image = land;
                }
                picture.clone()
            }
            None => images.add(land),
        };
        self.picture = Some(picture.clone());
        self.land = Some(Land {
            changes,
            cities: territory.cities().copied().collect(),
            borders: contours(&territory),
            held: territory.tally(|x, z| map.is_land(x as f32, z as f32)),
        });
        picture
    }

    /// Draw it over everything. Whether the player is done with it.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        sheet: Option<TextureId>,
        ground: TextureId,
        land: TextureId,
    ) -> bool {
        let id = egui::Id::new("border_story");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 164))
            .show(ctx, |ui| {
                let screen = ctx.content_rect();
                ui.set_min_size(screen.size());
                let layout = Layout::new(screen);
                theme::crown_window(ui, layout.window, layout.scale, sheet, TITLE);
                self.paint_map(ui, &layout, ground, land);
                self.paint_side(ui, &layout);
                self.controls(ui, &layout, sheet)
            })
            .inner
    }

    fn paint_map(&self, ui: &Ui, layout: &Layout, ground: TextureId, land: TextureId) {
        let (p, s) = (ui.painter(), layout.scale);
        let d = Diamond {
            center: layout.map.center(),
            width: layout.map.width(),
            aspect: layout.map.height() / layout.map.width(),
        };
        // A darker ground, for the colours on it to stand out.
        paint_map_layer(p, d, ground, Color32::from_gray(188));
        paint_map_layer(p, d, land, Color32::WHITE);
        if let Some(land) = &self.land {
            for border in &land.borders {
                let points = thinned(border.points.iter().map(|at| d.to_minimap(*at)));
                let ink = lighter(theme::team_color(Some(border.left)));
                p.add(Shape::line(points, Stroke::new(1.6 * s, ink)));
            }
        }
        p.add(Shape::closed_line(
            d.corners(0.).to_vec(),
            Stroke::new(1.5 * s, palette::GOLD),
        ));
        let Some(land) = &self.land else {
            return;
        };
        for city in &land.cities {
            let at = d.to_minimap(Vec2::new(city.x, city.z));
            theme::paint_diamond(p, at, 5.5 * s, palette::INK_DEEP);
            let ink = lighter(theme::team_color(Some(city.owner)));
            theme::paint_diamond(p, at, 3.8 * s, ink);
        }
        for (told, age) in self.just_told() {
            let id = told.event.city.0;
            let Some(city) = land.cities.iter().find(|city| city.id == id) else {
                continue;
            };
            let at = d.to_minimap(Vec2::new(city.x, city.z));
            let fade = ((1. - age) * 3.).min(1.);
            let ring = Stroke::new(1.6 * s, PALE.gamma_multiply(fade));
            p.circle_stroke(at, (8. + 12. * age) * s, ring);
            let font = FontId::proportional(15. * layout.text);
            let name = p.layout_no_wrap(told.city.clone(), font, Color32::PLACEHOLDER);
            let at = at - vec2(name.size().x * 0.5, name.size().y + 10. * s);
            shadowed(p, at, name, PALE.gamma_multiply(fade), fade);
        }
    }

    /// What has just befallen a city, with how much of its time on the map
    /// is up, 0..1.
    fn just_told(&self) -> impl Iterator<Item = (&Told, f32)> {
        let long = (NAMED * self.pace()).max(1.);
        self.told.iter().filter_map(move |told| {
            let age = (self.at - told.event.tick as f64) / long;
            (0. ..1.).contains(&age).then_some((told, age as f32))
        })
    }

    /// Who holds how much, and under it what has happened, the latest
    /// first.
    fn paint_side(&self, ui: &Ui, layout: &Layout) {
        let Some(land) = &self.land else {
            return;
        };
        let (p, s, t) = (ui.painter(), layout.scale, layout.text);
        let side = layout.side;
        let font = FontId::proportional(13. * t);
        let title = p.layout_no_wrap("Settled land".to_owned(), font, MUTED);
        let top = side.top() + title.size().y + 5. * t;
        p.galley(side.left_top(), title, MUTED);
        let bar = Rect::from_min_size(pos2(side.left(), top), vec2(side.width(), 12. * s));
        p.rect_filled(bar, 2., palette::INK_DEEP);
        let mut left = bar.left();
        for (player, _) in &self.players {
            let width = bar.width() * land.share(*player);
            let part = bar.with_min_x(left).with_max_x(left + width);
            p.rect_filled(part, 0., theme::team_color(Some(*player)));
            left += width;
        }
        let edge = Stroke::new(1., palette::GOLD_DIM);
        p.rect_stroke(bar, 2., edge, egui::StrokeKind::Outside);

        let row = 23. * t;
        let mut y = bar.bottom() + 8. * s;
        for (player, name) in &self.players {
            let share = land.share(*player);
            let holds = share > 0.;
            let middle = y + row * 0.5;
            let swatch = pos2(side.left() + 7. * t, middle);
            let colour = theme::team_color(Some(*player));
            let fade = if holds { 1. } else { 0.42 };
            theme::paint_diamond(p, swatch, 6. * t, colour.gamma_multiply(fade));
            let font = FontId::proportional(15. * t);
            let value = if holds {
                format!("{:.0}%", (share * 100.).max(1.))
            } else {
                "—".to_owned()
            };
            let value = p.layout_no_wrap(value, font.clone(), PALE.gamma_multiply(fade));
            let from = side.left() + 20. * t;
            let room = side.right() - value.size().x - 8. * t - from;
            let ink = TEXT.gamma_multiply(fade);
            let name = theme::wrapped_galley(ui, name, font, ink, room, 1);
            p.galley(pos2(from, middle - name.size().y * 0.5), name, ink);
            let at = pos2(side.right() - value.size().x, middle - value.size().y * 0.5);
            p.galley(at, value, PALE);
            y += row;
        }
        y += 6. * s;
        p.hline(
            side.x_range(),
            y,
            Stroke::new(1., palette::GOLD.gamma_multiply(0.36)),
        );
        y += 8. * s;

        let font = FontId::proportional(14. * t);
        let times = 46. * t;
        let past = self.told.iter().rev();
        let past = past.skip_while(|told| told.event.tick as f64 > self.at);
        for (index, told) in past.enumerate() {
            let fade = (1. - 0.09 * index as f32).max(0.4);
            let ink = told.ink.gamma_multiply(fade);
            let room = side.width() - times;
            let line = theme::wrapped_galley(ui, &told.line, font.clone(), ink, room, 3);
            if y + line.size().y > side.bottom() {
                break;
            }
            let when = clock(self.seconds(told.event.tick as f64));
            let when = p.layout_no_wrap(when, font.clone(), MUTED.gamma_multiply(fade));
            p.galley(pos2(side.left(), y), when, MUTED);
            let down = line.size().y + 5. * t;
            p.galley(pos2(side.left() + times, y), line, ink);
            y += down;
        }
    }

    fn seconds(&self, tick: f64) -> u32 {
        (tick / f64::from(self.tick_rate)) as u32
    }

    /// Play, the line to any moment, the time and the way back. Whether the
    /// player took it.
    fn controls(&mut self, ui: &Ui, layout: &Layout, sheet: Option<TextureId>) -> bool {
        let (p, s) = (ui.painter(), layout.scale);
        let (mark, word) = match (self.over(), self.playing) {
            (true, _) => (Mark::Restart, "Play again"),
            (_, true) => (Mark::Pause, "Pause"),
            (_, false) => (Mark::Play, "Play"),
        };
        // Named for what it is, not for what it does next, or it would be
        // another button after every press.
        let play = frame::button(ui, layout.play, "Play the match");
        let hot = play.hovered() || play.has_focus();
        let edge = if hot {
            palette::GOLD_BRIGHT
        } else {
            palette::GOLD
        };
        p.circle(
            layout.play.center(),
            layout.play.width() * 0.5,
            if hot {
                palette::BUTTON_HOVER
            } else {
                palette::INK_DEEP
            },
            Stroke::new(1.5 * s, edge),
        );
        let glyph = Rect::from_center_size(layout.play.center(), layout.play.size() * 0.52);
        paint_mark(p, glyph, mark, palette::GOLD_BRIGHT);
        if play.on_hover_text(word).clicked() {
            self.toggle();
        }

        let span = (self.to - self.from) as f64;
        let track = Rect::from_center_size(layout.line.center(), vec2(layout.line.width(), 7. * s));
        let x_of = |tick: f64| {
            let along = (tick - self.from as f64) / span;
            track.left() + track.width() * along.clamp(0., 1.) as f32
        };
        let line = ui
            .interact(layout.line, ui.id().with("moment"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        p.rect_filled(track, 3.5 * s, Color32::from_black_alpha(150));
        p.rect_filled(track.with_max_x(x_of(self.at)), 3.5 * s, palette::GOLD_DIM);
        for told in &self.told {
            let Some(taker) = told.taker else { continue };
            let ink = lighter(theme::team_color(Some(taker)));
            let x = x_of(told.event.tick as f64);
            p.vline(
                x,
                track.top() - 5. * s..=track.bottom() + 5. * s,
                Stroke::new(2. * s, ink),
            );
        }
        let knob = pos2(x_of(self.at), track.center().y);
        p.circle(
            knob,
            7. * s,
            palette::GOLD_BRIGHT,
            Stroke::new(1.5 * s, palette::INK_DEEP),
        );
        self.held = line.dragged() || line.is_pointer_button_down_on();
        if let Some(pointer) = line.interact_pointer_pos().or(line.hover_pos()) {
            let along = ((pointer.x - track.left()) / track.width()).clamp(0., 1.);
            let tick = self.from as f64 + span * f64::from(along);
            if self.held || line.clicked() {
                self.go(tick);
            } else {
                line.on_hover_text(clock(self.seconds(tick)));
            }
        }

        let now = clock(self.seconds(self.at));
        let end = clock(self.seconds(self.to as f64));
        p.text(
            layout.clock.center(),
            Align2::CENTER_CENTER,
            format!("{now} / {end}"),
            FontId::proportional(15. * layout.text),
            TEXT,
        );
        let back = frame::action_button(ui, layout.back, "Back", sheet, true, true);

        // The keys a player tries first, unless one of the buttons has them.
        let free = ui.memory(|memory| memory.focused().is_none());
        let pressed = |key| ui.input(|input| input.key_pressed(key));
        if free && pressed(Key::Space) {
            self.toggle();
        }
        for (key, step) in [(Key::ArrowLeft, -0.05), (Key::ArrowRight, 0.05)] {
            if pressed(key) {
                self.go(self.at + span * step);
            }
        }
        back || pressed(Key::Escape)
    }
}

/// What happened, as it is told to `me`.
fn line(what: What, city: &str, me: PlayerId, name: impl Fn(PlayerId) -> String) -> String {
    let who = |player: PlayerId| match player {
        _ if player == me => "You".to_owned(),
        _ => capitalised(&name(player)),
    };
    let whom = |player: PlayerId| match player {
        _ if player == me => "you".to_owned(),
        _ => name(player),
    };
    match what {
        What::Founded { by } => format!("{} founded {city}", who(by)),
        What::Taken { by, from } if from.is_neutral() => format!("{} took {city}", who(by)),
        What::Taken { by, from } => format!("{} took {city} from {}", who(by), whom(from)),
        What::Lost { .. } => format!("{city} was abandoned"),
        What::Left { player } => format!("{} gave up", who(player)),
    }
}

/// Green for what the player gained, red for what they lost.
fn ink(what: What, me: PlayerId) -> Color32 {
    match what {
        What::Founded { by } | What::Taken { by, .. } if by == me => palette::BONUS,
        What::Taken { from, .. } if from == me => palette::DANGER,
        What::Lost { by } if by == me => palette::DANGER,
        _ => TEXT,
    }
}

/// Every player's land in their colour, clear where it is nobody's.
fn land_picture(territory: &Territory, map: &GameMap) -> Image {
    let half = map.half();
    let side = half as usize * 2 / COARSE + 1;
    let colours: BTreeMap<u8, [u8; 3]> = (1..=8)
        .map(|id| (id, crate::render::team_rgb(Some(PlayerId(id)))))
        .collect();
    let mut data = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        for column in 0..side {
            let tile = |at: usize| (at * COARSE) as i32 - half;
            let (x, z) = (tile(column), tile(row));
            let owner = territory.owner(x, z);
            let colour = owner.and_then(|owner| colours.get(&owner.0));
            let [r, g, b] = colour.copied().unwrap_or_default();
            let alpha = match colour {
                None => 0,
                Some(_) if map.is_land(x as f32, z as f32) => ON_LAND,
                Some(_) => AT_SEA,
            };
            data.extend([r, g, b, alpha]);
        }
    }
    let size = Extent3d {
        width: side as u32,
        height: side as u32,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

fn lighter(colour: Color32) -> Color32 {
    colour.lerp_to_gamma(Color32::WHITE, 0.24)
}

/// A line with no two points nearer to each other than a pixel or so. It
/// still ends where it ended.
fn thinned(points: impl Iterator<Item = Pos2>) -> Vec<Pos2> {
    let mut kept: Vec<Pos2> = Vec::new();
    let mut last = None;
    for point in points {
        last = Some(point);
        if kept.last().is_none_or(|kept| kept.distance(point) >= 1.5) {
            kept.push(point);
        }
    }
    if let Some(last) = last.filter(|last| kept.last() != Some(last)) {
        kept.push(last);
    }
    kept
}

fn shadowed(p: &Painter, at: Pos2, text: std::sync::Arc<egui::Galley>, ink: Color32, fade: f32) {
    let shade = Color32::from_black_alpha((210. * fade) as u8);
    for off in [vec2(0., 1.5), vec2(1.2, 0.), vec2(-1.2, 0.)] {
        p.galley_with_override_text_color(at + off, text.clone(), shade);
    }
    p.galley_with_override_text_color(at, text, ink);
}

/// The window at full scale, and how far its frame stands out past it.
const SIZE: egui::Vec2 = vec2(948., 668.);
const FRAME: egui::Vec2 = vec2(30., 40.);
const HEADER: f32 = 104.;
const FOOTER: f32 = 78.;
const INSET: f32 = 30.;
const SIDE: f32 = 270.;

struct Layout {
    window: Rect,
    scale: f32,
    /// The scale of the words, which stay legible in a small window.
    text: f32,
    map: Rect,
    side: Rect,
    play: Rect,
    line: Rect,
    clock: Rect,
    back: Rect,
}

impl Layout {
    fn new(screen: Rect) -> Self {
        let room = screen.size() - 2. * FRAME;
        // On a large screen the map is worth more than its usual size.
        let s = (room.x / SIZE.x).min(room.y / SIZE.y).clamp(0.05, 1.3);
        let window = Rect::from_center_size(screen.center() - vec2(0., 8. * s), SIZE * s);
        let body = Rect::from_min_max(
            window.min + vec2(INSET, HEADER) * s,
            window.max - vec2(INSET, FOOTER) * s,
        );
        let map = body.with_max_x(body.right() - (SIDE + 24.) * s);
        let foot = window.bottom() - FOOTER * 0.5 * s;
        let across = |from: f32, to: f32, height: f32| {
            Rect::from_x_y_ranges(
                window.left() + from * s..=window.left() + to * s,
                foot - height * 0.5 * s..=foot + height * 0.5 * s,
            )
        };
        let end = SIZE.x - INSET;
        Self {
            window,
            scale: s,
            text: s.max(0.74),
            map,
            side: body.with_min_x(body.right() - SIDE * s),
            play: across(INSET, INSET + 44., 44.),
            line: across(INSET + 66., end - 270., 34.),
            clock: across(end - 258., end - 130., 34.),
            back: across(end - 118., end, 42.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event as Input, Modifiers, PointerButton};
    use shared::MapKind;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);
    const RATE: u32 = 20;

    fn city(id: u64, owner: PlayerId, x: f32) -> Claim {
        Claim::new(id, owner, x, 0.)
    }

    /// Ten minutes: a city each, one more founded after two of them and
    /// taken after five.
    fn chronicle() -> Chronicle {
        let mut told = Chronicle::default();
        let (mine, theirs) = (city(1, ME, -60.), city(2, RIVAL, 60.));
        told.note(0, &[mine, theirs]);
        told.note(2400, &[mine, theirs, city(3, ME, 0.)]);
        told.note(6000, &[mine, theirs, city(3, RIVAL, 0.)]);
        told
    }

    fn story() -> Story {
        let name = |_| "the Franks".to_owned();
        let city = |id: EntityId| (id.0 == 3).then(|| "Kyiv".to_owned());
        Story::new(&chronicle(), 12_000, RATE, ME, name, city)
    }

    #[test]
    fn it_tells_what_happened_from_the_players_side() {
        let story = story();
        let lines: Vec<&str> = story.told.iter().map(|told| told.line.as_str()).collect();
        assert_eq!(lines, ["You founded Kyiv", "The Franks took Kyiv from you"]);
        assert_eq!(story.told[1].taker, Some(RIVAL));
        let names: Vec<&str> = story.players.iter().map(|(_, name)| &**name).collect();
        assert_eq!(names, ["You", "The Franks"]);
        let told = |what| line(what, "Paris", ME, |p| format!("the {}s", p.0));
        let (by, from) = (PlayerId(2), PlayerId(3));
        assert_eq!(
            told(What::Taken { by, from }),
            "The 2s took Paris from the 3s"
        );
        assert_eq!(
            told(What::Taken {
                by: ME,
                from: PlayerId::NEUTRAL
            }),
            "You took Paris"
        );
        assert_eq!(told(What::Lost { by }), "Paris was abandoned");
        assert_eq!(told(What::Left { player: by }), "The 2s gave up");
    }

    #[test]
    fn it_plays_to_the_end_and_then_again() {
        let mut story = story();
        story.go(6000.);
        story.advance(1.);
        assert_eq!(story.at, 6500.);
        assert!(story.playing);
        story.toggle();
        story.advance(5.);
        assert_eq!(story.at, 6500.);
        story.toggle();
        story.advance(LENGTH);
        assert!(story.over() && !story.playing);
        assert_eq!(story.seconds(story.at), 600);
        story.toggle();
        assert!(story.playing && !story.over());
        assert_eq!(story.at, 0.);
    }

    #[test]
    fn it_hurries_through_the_quiet_minutes_alone() {
        let mut story = story();
        // Kyiv is founded at tick 2400 and taken at 6000.
        let mut step = |at: f64| {
            story.go(at);
            story.playing = true;
            story.advance(0.1);
            story.at - at
        };
        for (at, ticks) in [
            (0., 200.),
            (2000., 50.),
            (2400., 50.),
            (3200., 50.),
            (3400., 200.),
            (5600., 50.),
            (6800., 50.),
            (7000., 200.),
        ] {
            assert_eq!(step(at), ticks, "{at}");
        }
        // However slow the frames, the moment itself is not leapt over.
        story.go(0.);
        let (mut frames, mut seen) = (0, 0);
        while !story.over() {
            story.playing = true;
            story.advance(0.1);
            frames += 1;
            seen += usize::from(story.just_told().next().is_some());
        }
        assert!((100..160).contains(&frames), "{frames}");
        assert_eq!(seen, 2 * (NAMED * 10.) as usize);
    }

    #[test]
    fn the_land_is_as_it_was_at_the_moment_shown() {
        let chronicle = chronicle();
        let map = GameMap::generate(MapKind::Open, 7, 100);
        let mut images = Assets::<Image>::default();
        let mut story = story();
        let mut at = |story: &mut Story, minute: f64| {
            story.go(minute * 60. * f64::from(RATE));
            let picture = story.follow(0., &chronicle, &map, &mut images);
            let image = images.get(&picture).unwrap();
            let side = image.width() as usize;
            let middle = (side / 2 * side + side / 2) * 4;
            let texel = image.data.as_ref().unwrap()[middle..middle + 4].to_vec();
            let land = story.land.as_ref().unwrap();
            (picture, texel, land.share(ME), land.share(RIVAL))
        };
        let [r, g, b] = crate::render::team_rgb(Some(ME));
        let (first, texel, mine, theirs) = at(&mut story, 1.);
        assert_eq!(texel[3], 0);
        // A capital each, and between them all there is to hold.
        assert_eq!((mine, theirs), (0.5, 0.5));
        let (second, texel, more, _) = at(&mut story, 3.);
        assert_eq!(texel, [r, g, b, ON_LAND]);
        assert!(more > mine);
        // The same image throughout: only what is in it changes.
        assert_eq!(first, second);
        let (_, texel, less, theirs) = at(&mut story, 9.);
        assert_eq!(texel[..3], crate::render::team_rgb(Some(RIVAL)));
        assert!(less < mine && (theirs - more).abs() < 0.01);
    }

    #[test]
    fn a_city_is_named_on_the_map_for_a_moment() {
        let mut story = story();
        let mut named = |minute: f64| {
            story.go(minute * 1200.);
            let names = story.just_told().map(|(told, _)| told.city.clone());
            names.collect::<Vec<_>>()
        };
        assert!(named(1.9).is_empty());
        assert_eq!(named(2.1), ["Kyiv"]);
        assert!(named(4.9).is_empty());
        assert_eq!(named(5.), ["Kyiv"]);
    }

    #[test]
    fn everything_is_in_the_window_and_apart() {
        for size in [
            vec2(1920., 1080.),
            vec2(1440., 900.),
            vec2(1280., 720.),
            vec2(720., 480.),
            vec2(600., 400.),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let layout = Layout::new(screen);
            let parts = [
                layout.map,
                layout.side,
                layout.play,
                layout.line,
                layout.clock,
                layout.back,
            ];
            assert!(screen.contains_rect(layout.window), "{size:?}");
            for (i, part) in parts.iter().enumerate() {
                assert!(layout.window.contains_rect(*part), "{size:?} {i}");
                let others = parts.iter().skip(i + 1);
                assert!(others.clone().all(|other| !part.intersects(*other)));
            }
        }
    }

    #[test]
    fn the_line_the_button_and_the_keys_work() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let layout = Layout::new(screen);
        let mut story = story();
        let texture = TextureId::default();
        let pass = |story: &mut Story, events: Vec<Input>| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            let done = story.show(&ctx, None, texture, texture);
            ctx.end_pass().drop_without_applying_deltas();
            done
        };
        let press = |pos, pressed| Input::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let key = |key| Input::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        // Nothing worked out yet: nothing to draw, and no harm done.
        pass(&mut story, vec![]);
        let map = GameMap::generate(MapKind::Open, 7, 100);
        story.go(7000.);
        story.follow(0., &chronicle(), &map, &mut Assets::default());
        pass(&mut story, vec![]);
        assert!(crate::ui::blocks_shortcuts(&ctx));

        let middle = layout.line.center();
        pass(&mut story, vec![Input::PointerMoved(middle)]);
        pass(&mut story, vec![press(middle, true)]);
        assert!(story.held);
        assert!((story.at - 6000.).abs() < 30., "{}", story.at);
        // Held by the pointer, it doesn't play on under it.
        story.advance(1.);
        assert!((story.at - 6000.).abs() < 30.);
        let end = pos2(layout.line.right() + 40., middle.y);
        pass(&mut story, vec![Input::PointerMoved(end)]);
        assert!(story.over());
        pass(&mut story, vec![press(end, false)]);
        assert!(!story.held);

        let play = layout.play.center();
        for expected in [true, false, true] {
            pass(&mut story, vec![Input::PointerMoved(play)]);
            pass(&mut story, vec![press(play, true)]);
            pass(&mut story, vec![press(play, false)]);
            assert_eq!(story.playing, expected);
        }
        assert!(story.at < 1.);
        pass(&mut story, vec![key(Key::Space)]);
        assert!(!story.playing);
        pass(&mut story, vec![key(Key::ArrowRight)]);
        assert_eq!(story.at, 600.);

        assert!(!pass(&mut story, vec![]));
        assert!(pass(&mut story, vec![key(Key::Escape)]));
        let back = layout.back.center();
        pass(&mut story, vec![Input::PointerMoved(back)]);
        assert!(!pass(&mut story, vec![press(back, true)]));
        assert!(pass(&mut story, vec![press(back, false)]));
    }
}
