//! Natural Earth 5.1.2 (public domain), grouped into campaign provinces.
//! tools/art/conquest/provinces.py prepares the shared outlines, two levels of
//! stroke detail, and fill triangles in the saved 1440 × 612 chart coordinates.
use std::sync::{Arc, OnceLock};

use egui::{Mesh, Painter, Shape};
use sim::conquest::Route;

use super::*;

pub(super) struct Region {
    pub id: String,
    pub pin: Pos2,
    islands: Vec<Island>,
}

struct Island {
    bounds: Rect,
    border: Vec<Pos2>,
    faces: Vec<u16>,
    detail: Vec<Ink>,
    overview: Vec<Ink>,
}

struct Ink {
    at: Pos2,
    normal: Vec2,
    // Other side of the edge leaving this vertex. None faces the sea.
    neighbor: Option<usize>,
}

impl Ink {
    fn outline(points: &[Pos2], neighbors: &[Option<usize>], indices: &[u16]) -> Vec<Self> {
        let n = indices.len();
        let point = |i| points[usize::from(indices[i])];
        (0..n)
            .map(|i| {
                let at = point(i);
                let a = at - point((i + n - 1) % n);
                let b = point((i + 1) % n) - at;
                let m = (a.normalized() + b.normalized()).rot90() * 0.5;
                Self {
                    at,
                    // Limit the miter at sharp headlands.
                    normal: m / m.length_sq().max(0.52),
                    neighbor: neighbors[usize::from(indices[i])],
                }
            })
            .collect()
    }

    fn draws(&self, owner: usize, shades: &[Paint]) -> bool {
        // Highlight wins, with a stable tie-break for equally weighted neighbors.
        self.neighbor
            .is_none_or(|other| (shades[owner].weight, owner) > (shades[other].weight, other))
    }
}

pub(super) fn world() -> &'static [Region] {
    #[derive(serde::Deserialize)]
    struct Entry {
        id: String,
        pin: [f32; 2],
        pieces: Vec<Piece>,
    }
    #[derive(serde::Deserialize)]
    struct Piece {
        border: Vec<[f32; 2]>,
        faces: Vec<u16>,
        overview: Vec<u16>,
        #[serde(default)]
        frontiers: Vec<[usize; 3]>,
    }

    static REGIONS: OnceLock<Vec<Region>> = OnceLock::new();
    REGIONS.get_or_init(|| {
        let data: Vec<Entry> =
            serde_json::from_str(include_str!("world.json")).expect("built-in atlas geometry");
        data.into_iter()
            .map(|entry| Region {
                id: entry.id,
                pin: entry.pin.into(),
                islands: entry
                    .pieces
                    .into_iter()
                    .map(|piece| {
                        let border: Vec<Pos2> = piece.border.into_iter().map(Into::into).collect();
                        let mut neighbors = vec![None; border.len()];
                        for [first, end, other] in piece.frontiers {
                            neighbors[first..end].fill(Some(other));
                        }
                        let indices: Vec<_> = (0..border.len() as u16).collect();
                        Island {
                            bounds: Rect::from_points(&border),
                            detail: Ink::outline(&border, &neighbors, &indices),
                            overview: Ink::outline(&border, &neighbors, &piece.overview),
                            border,
                            faces: piece.faces,
                        }
                    })
                    .collect(),
            })
            .collect()
    })
}

pub(super) fn region(id: &str) -> Option<&'static Region> {
    world().iter().find(|r| r.id == id)
}

impl Region {
    pub fn contains(&self, at: Pos2) -> bool {
        self.islands.iter().any(|island| {
            if !island.bounds.contains(at) {
                return false;
            }
            let mut inside = false;
            let mut prev = *island.border.last().unwrap();
            for &q in &island.border {
                if (q.y > at.y) != (prev.y > at.y)
                    && at.x < q.x + (prev.x - q.x) * (at.y - q.y) / (prev.y - q.y)
                {
                    inside = !inside;
                }
                prev = q;
            }
            inside
        })
    }
}

/// Land and continuous ink ribbons share one mesh. An idle frame submits an
/// Arc, without walking the coast vertices or building per-island egui paths.
#[derive(Default)]
pub(super) struct Cache {
    key: Option<(Projection, Vec<Paint>, f32)>,
    mesh: Arc<Mesh>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Paint {
    fill: Color32,
    edge: Color32,
    weight: u8,
}

impl Cache {
    pub fn paint(
        &mut self,
        p: &Painter,
        projection: Projection,
        pins: &[Pin],
        hover: Option<usize>,
        relief: bool,
        replay: Option<&playback::Frame>,
    ) {
        let shades: Vec<_> = pins
            .iter()
            .enumerate()
            .map(|(i, pin)| {
                // Live selections have their own layer. Turn playback keeps
                // its original tint, including the change of ownership.
                let illuminated = (replay.is_some() && pin.selected) || hover == Some(i);
                let (edge, weight) = if illuminated {
                    (Color32::from_rgb(255, 221, 133), 4)
                } else if pin.moving {
                    (MARCH, 3)
                } else if let Some(c) = pin.owner {
                    (
                        c.lerp_to_gamma(Color32::WHITE, 0.32),
                        if pin.source || pin.home { 3 } else { 2 },
                    )
                } else if pin.adjacent {
                    (GOLD_BRIGHT, 1)
                } else {
                    (Color32::from_rgb(58, 52, 39), 0)
                };
                let pigment = |owner: Option<Color32>| {
                    if relief {
                        match owner {
                            Some(team) => theme::with_alpha(
                                team,
                                if projection.scale < 1.8 { 200 } else { 173 },
                            ),
                            None if illuminated => theme::with_alpha(GOLD_BRIGHT, 60),
                            None => Color32::TRANSPARENT,
                        }
                    } else {
                        owner.unwrap_or(Color32::from_rgb(137, 133, 103))
                    }
                };
                let fill = replay
                    .and_then(|frame| frame.tint(&pin.region.id, pigment))
                    .unwrap_or_else(|| pigment(pin.owner));
                Paint { fill, edge, weight }
            })
            .collect();

        self.submit(p, projection, shades);
    }

    /// Repaint only the two provinces trading focus. Pins, hit tests and
    /// orders use the current selection throughout, even on the first frame.
    pub fn wash(
        &mut self,
        p: &Painter,
        projection: Projection,
        pins: &[Pin],
        hover: Option<usize>,
        id: Option<egui::Id>,
    ) {
        use egui::emath::ease_in_ease_out as ease;
        const SECONDS: f32 = 0.180;
        let Some(next) = pins.iter().position(|pin| pin.selected) else {
            return;
        };
        // The pin indices are the fixed order of the built-in atlas.
        let (old, t) = id.map_or((next, 1.), |id| {
            crate::ui::motion::transition(p.ctx(), id, next, SECONDS)
        });
        let mut shades = vec![Paint::default(); pins.len()];
        let mut light = |i: usize, opacity: f32, progress: f32, weight| {
            // An independent province already has a tint under the pointer.
            let rest = if pins[i].owner.is_some() || hover == Some(i) {
                0.11
            } else {
                0.20
            };
            let peak = rest + 0.07;
            let fill = if progress < 0.64 {
                peak * ease(progress / 0.64)
            } else {
                peak - 0.07 * ease((progress - 0.64) / 0.36)
            };
            shades[i] = Paint {
                fill: Color32::from_rgb(255, 229, 160).gamma_multiply(opacity * fill),
                edge: Color32::from_rgb(255, 221, 133).gamma_multiply(opacity),
                weight,
            };
        };
        if old != next && t * SECONDS < 0.115 {
            light(old, (1. - t * SECONDS / 0.115).powi(2), 1., 3);
        }
        light(next, 0.18 + 0.82 * ease(t), t, 4);
        self.submit(p, projection, shades);
    }

    fn submit(&mut self, p: &Painter, projection: Projection, shades: Vec<Paint>) {
        let key = (projection, shades, p.pixels_per_point());
        if self.key.as_ref() != Some(&key) {
            // Reuse our buffers during camera motion. If the renderer still owns
            // the old frame, a fresh mesh avoids cloning geometry about to be cleared.
            if Arc::get_mut(&mut self.mesh).is_none() {
                self.mesh = Arc::default();
            }
            let mesh = Arc::make_mut(&mut self.mesh);
            mesh.indices.clear();
            mesh.vertices.clear();
            build(mesh, projection, &key.1, key.2);
            self.key = Some(key);
        }
        p.add(Shape::mesh(Arc::clone(&self.mesh)));
    }
}

impl Atlas {
    /// The campaign review uses the same terrain and borders as the order map.
    /// Only rebuild the political mesh when ownership or focus actually changes.
    pub(in crate::conquest) fn review(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        board: &Board,
        run: &crate::conquest::Run,
        reel: &crate::conquest::chronicle::Reel,
        data: &sim::EmpireData,
    ) {
        let proj = View::default().projection(rect);
        let p = &ui.painter().with_clip_rect(rect);
        let step = reel.cursor.checked_sub(1).and_then(|i| run.steps().get(i));
        sea(ui, p, proj, self.relief);
        // Clip both halves of Pacific routes to the painted globe.
        let p = &p.with_clip_rect(Rect::from_min_max(
            proj.project(Pos2::ZERO),
            proj.project(WORLD.to_pos2()),
        ));
        let shades = world()
            .iter()
            .map(|r| {
                let owner = reel.owners.get(&r.id).map(color);
                let lit = step.is_some_and(|s| s.to == r.id || s.inherited.contains(&r.id));
                Paint {
                    fill: match owner {
                        Some(c) => theme::with_alpha(c, if lit { 235 } else { 194 }),
                        None => Color32::TRANSPARENT,
                    },
                    edge: if lit {
                        GOLD_BRIGHT
                    } else {
                        owner.map_or(Color32::from_rgb(58, 52, 39), |c| {
                            c.lerp_to_gamma(Color32::WHITE, 0.33)
                        })
                    },
                    weight: if lit {
                        4
                    } else if owner.is_some() {
                        2
                    } else {
                        0
                    },
                }
            })
            .collect();
        self.chart.submit(p, proj, shades);
        if let Some(s) = step {
            let leg = Leg::new(board, &s.from, &s.to);
            let ink = if s.attacker == run.campaign.human {
                GOLD_BRIGHT
            } else {
                PARCHMENT
            };
            let phase = if reel.playing {
                (reel.elapsed / 0.32).min(1.)
            } else {
                1.
            };
            for shift in [0., leg.wrap]
                .into_iter()
                .take(if leg.wrap == 0. { 1 } else { 2 })
            {
                let points = (0..=24)
                    .map(|i| proj.project(leg.at(phase * i as f32 / 24.) + vec2(shift, 0.)))
                    .collect::<Vec<_>>();
                p.add(Shape::line(points.clone(), (4., INK_DEEP)));
                p.add(Shape::line(points, (2., ink)));
            }
            let at = proj.project(leg.at(1.) + vec2(leg.wrap, 0.));
            let pulse = (reel.elapsed / 1.15).clamp(0., 1.);
            if reel.playing {
                p.circle_stroke(
                    at,
                    12. + 25. * pulse,
                    (2., GOLD_BRIGHT.gamma_multiply(1. - pulse)),
                );
            }
            p.circle_stroke(at, 12., (1.5, GOLD_BRIGHT));
            theme::paint_diamond(p, at, 5., GOLD_BRIGHT);
        }
        let radius = (proj.scale * 10.).clamp(3., 10.);
        for r in world()
            .iter()
            .filter(|r| run.campaign.position.capital_of(&r.id).is_some())
        {
            let at = proj.project(r.pin);
            let team = reel.owners.get(&r.id).map_or(INK, color);
            p.circle_filled(at, radius + 1., INK_DEEP);
            p.circle_filled(at, radius, team.lerp_to_gamma(INK_DEEP, 0.48));
            p.circle_stroke(at, radius, (1., GOLD_BRIGHT));
            if radius >= 5. {
                crown(p, at, radius * 0.65, GOLD_BRIGHT);
            }
        }
        let response = ui.interact(rect, ui.id().with("historic province"), Sense::hover());
        if let Some(at) = response.hover_pos() {
            let point = proj.inverse(at);
            if let Some(r) = world().iter().find(|r| r.contains(point)) {
                let who = reel
                    .owners
                    .get(&r.id)
                    .map_or("Independent", |id| &data.empires[id].name);
                response.on_hover_text(format!("{}  ·  {who}", board.provinces()[&r.id].name));
            }
        }
    }
}

fn build(mesh: &mut Mesh, proj: Projection, shades: &[Paint], pixels_per_point: f32) {
    let pixels = proj.scale * pixels_per_point;
    let visible = Rect::from_min_max(proj.inverse(proj.rect.min), proj.inverse(proj.rect.max))
        .expand(8. / proj.scale);
    let mut sheets: Vec<_> = world()
        .iter()
        .enumerate()
        .filter(|(i, _)| shades[*i] != Paint::default())
        .flat_map(|(owner, r)| {
            r.islands
                .iter()
                .filter(|island| visible.intersects(island.bounds))
                .map(move |island| (island, owner))
        })
        .collect();

    // The terrain, political fill and picker always use the detailed ring.
    // Only the fine ink needs thinning when several bends share one pixel.
    for &(island, owner) in &sheets {
        let style = &shades[owner];
        if style.fill == Color32::TRANSPARENT {
            continue;
        }
        let start = mesh.vertices.len() as u32;
        for &pt in &island.border {
            mesh.colored_vertex(proj.project(pt), style.fill);
        }
        mesh.indices
            .extend(island.faces.iter().map(|&i| start + u32::from(i)));
    }

    sheets.sort_by_key(|&(_, owner)| shades[owner].weight);
    for (island, owner) in sheets {
        if island.bounds.size().max_elem() * pixels < 2.5
            && island.detail.iter().all(|v| v.neighbor.is_none())
        {
            continue;
        }
        let outline = if pixels < 1.45 {
            &island.overview
        } else {
            &island.detail
        };
        ribbon(mesh, proj, outline, owner, shades);
    }
}

fn ribbon(mesh: &mut Mesh, proj: Projection, outline: &[Ink], owner: usize, shades: &[Paint]) {
    // Cover a full pixel on each side of the solid stroke. A narrower ramp
    // flickers between the center ink and its dark keyline on shallow slopes.
    let style = &shades[owner];
    let s = 0.08 + 0.16 * f32::from(style.weight);
    let keyline = Color32::from_black_alpha(93).gamma_multiply_u8(style.edge.a());
    let stops = [
        (-s - 1.85, Color32::TRANSPARENT),
        (-s - 1.0, keyline),
        (-s, style.edge),
        (s, style.edge),
        (s + 1.0, keyline),
        (s + 1.85, Color32::TRANSPARENT),
    ];
    let stride = stops.len() as u32;
    let first = mesh.vertices.len() as u32;
    let mut prev = first + (outline.len() as u32 - 1) * stride;
    let mut start = outline.last().unwrap();
    for end in outline {
        let base = mesh.vertices.len() as u32;
        let screen = proj.project(end.at);
        for (offset, tint) in stops {
            mesh.colored_vertex(screen + end.normal * offset, tint);
        }
        if start.draws(owner, shades) {
            for i in 0..stride - 1 {
                let a = prev + i;
                let b = base + i;
                mesh.add_triangle(a, b, b + 1);
                mesh.add_triangle(a, b + 1, a + 1);
            }
        }
        prev = base;
        start = end;
    }
}

pub(super) fn sea(ui: &egui::Ui, p: &Painter, proj: Projection, relief: Option<egui::TextureId>) {
    let r = proj.rect;
    let frame = Rect::from_min_max(proj.project(Pos2::ZERO), proj.project(WORLD.to_pos2()));
    // When the entire globe fits, frame it with a narrow cartouche instead
    // of stretching the projected coastline to the aspect ratio of the UI.
    p.rect_filled(r, 0, INK);
    if frame.top() - r.top() > 72. && r.width() > 400. {
        let center = pos2(r.center().x, (frame.top() + r.top()) * 0.5);
        let g = theme::display_galley(ui, "World Atlas", 18., 2., GOLD_BRIGHT);
        for side in [-1., 1.] {
            let x = center.x + side * (g.size().x * 0.5 + 18.);
            let end = x + side * 70.;
            p.line_segment([pos2(x, center.y), pos2(end, center.y)], (1., GOLD_DIM));
            theme::paint_diamond(p, pos2(x, center.y), 3., GOLD);
        }
        p.galley(center - g.size() * 0.5, g, GOLD_BRIGHT);
    }
    if r.contains_rect(frame) {
        p.rect_stroke(frame.expand(3.), 0, (1., GOLD_DIM), StrokeKind::Outside);
    }
    if let Some(texture) = relief {
        p.image(
            texture,
            frame,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        p.rect_filled(frame, 0, Color32::from_rgb(28, 72, 91));
    }
    // Keep the rose out of the way when panning over land or a nameplate.
    let rose = r.min + vec2(60., 60.);
    if !r.contains_rect(frame)
        && r.width() > 560.
        && frame.shrink(35.).contains(rose)
        && !world().iter().any(|reg| {
            proj.project(reg.pin).distance(rose) < 125. || reg.contains(proj.inverse(rose))
        })
    {
        theme::paint_compass_rose(p, rose, 35., 0.);
    }
    for (at, name) in [
        (pos2(150., 362.), "Pacific"),
        (pos2(612., 158.), "Atlantic"),
        (pos2(1008., 429.), "Indian Ocean"),
    ] {
        let pt = proj.project(at);
        if !r.shrink(70.).contains(pt) {
            continue;
        }
        let tint = Color32::from_rgba_unmultiplied(198, 230, 232, 137);
        let size = (proj.scale * 16.).clamp(10., 18.);
        let text = theme::display_galley(ui, name, size, size * 0.18, tint);
        p.galley(pt - text.size() * 0.5, text, tint);
    }
}

fn across_pacific(from: Pos2, to: Pos2) -> f32 {
    let dx = to.x - from.x;
    if dx.abs() > WORLD.x / 2. {
        dx.signum() * WORLD.x
    } else {
        0.
    }
}

pub(super) const MARCH: Color32 = Color32::from_rgb(124, 222, 255);
/// A preview, the arrowhead and a moving army follow the same curve.
pub(super) struct Leg {
    from: Pos2,
    delta: Vec2,
    bend: Vec2,
    pub wrap: f32,
    pub sea: bool,
}

impl Leg {
    pub(super) fn new(board: &Board, from: &str, to: &str) -> Self {
        let a = region(from).expect("a pin for every province").pin;
        let b = region(to).expect("a pin for every province").pin;
        let wrap = across_pacific(a, b);
        let delta = b - a - vec2(wrap, 0.);
        let sea = board.provinces()[from].routes[to] == Route::Sea;
        // Use the same side in either direction, even for a north-south march.
        let east = if delta.x < 0. || (delta.x == 0. && delta.y < 0.) {
            -delta
        } else {
            delta
        };
        let bend = match (from, to) {
            // Take the Atlantic lanes south of Greenland.
            ("britain" | "north", "canada") | ("canada", "britain" | "north") => vec2(0., 30.),
            _ => east.rot90().normalized() * (delta.length() * 0.16).clamp(6., 56.),
        };
        Self {
            from: a,
            delta,
            wrap,
            sea,
            bend,
        }
    }

    pub(super) fn at(&self, t: f32) -> Pos2 {
        self.from + self.delta * t + self.bend * (4. * t * (1. - t))
    }

    fn arrow_index(&self, scale: f32) -> usize {
        if self.sea && self.delta.length() * scale > 155. {
            17
        } else {
            13
        }
    }

    pub(super) fn arrow_offset(&self, scale: f32) -> Vec2 {
        (self.at(self.arrow_index(scale) as f32 / 24.) - self.from) * scale
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Line {
    Attack,
    Invasion,
    March,
    Support(Color32),
}

pub(super) fn orders(
    p: &Painter,
    proj: Projection,
    board: &Board,
    options: &Routes,
    target: &str,
    sheet: Option<egui::TextureId>,
) {
    let leg = |from: &str, to: &str, kind: Line, arrow: bool| {
        route(p, proj, Leg::new(board, from, to), kind, arrow, sheet);
    };
    if let Some(forecast) = options.attacks.get(target) {
        let e = &forecast.battle.expedition;
        leg(
            &e.from,
            target,
            if forecast.battle.defending {
                Line::Invasion
            } else {
                Line::Attack
            },
            true,
        );
        if options.pending {
            for id in &e.attacking_support {
                leg(id, target, Line::Support(color(&e.attacker)), false);
            }
            if let sim::conquest::Target::Rival { owner, .. } = &e.target {
                for id in &e.defending_support {
                    leg(id, target, Line::Support(color(owner)), false);
                }
            }
        }
    } else if let Some(path) = options.moves.get(target) {
        for pair in path.windows(2) {
            leg(&pair[0], &pair[1], Line::March, pair[1] == target);
        }
    }
}

pub(super) fn route(
    p: &Painter,
    proj: Projection,
    leg: Leg,
    line: Line,
    arrow: bool,
    sheet: Option<egui::TextureId>,
) {
    let Leg {
        wrap, delta, sea, ..
    } = leg;

    let weight = 4.;
    let light = match line {
        Line::Attack => Color32::from_rgb(255, 212, 99),
        Line::March => MARCH,
        Line::Invasion => Color32::from_rgb(255, 128, 104),
        Line::Support(c) => c.lerp_to_gamma(Color32::WHITE, 0.54),
    };
    // Pacific crossings continue at the other side of the chart.
    let frame = Rect::from_min_max(proj.project(Pos2::ZERO), proj.project(WORLD.to_pos2()));
    let pen = p.with_clip_rect(frame);
    for shift in [0., wrap].into_iter().take(if wrap == 0. { 1 } else { 2 }) {
        let points: Vec<_> = (0..=24)
            .map(|i| {
                let t = i as f32 / 24.;
                proj.project(leg.at(t) + vec2(shift, 0.))
            })
            .collect();
        if !Rect::from_points(&points).intersects(proj.rect) {
            continue;
        }
        let shadow = INK_DEEP.gamma_multiply(0.84);
        pen.add(Shape::line(
            points.clone(),
            Stroke::new(weight + 2.8, shadow),
        ));
        let stroke = Stroke::new(weight, light);
        if sea {
            pen.extend(Shape::dashed_line(&points, stroke, 7., 4.));
        } else if matches!(line, Line::Support(_)) {
            pen.add(Shape::line(points.clone(), stroke));
            pen.add(Shape::line(points.clone(), Stroke::new(1.5, shadow)));
        } else {
            pen.add(Shape::line(points.clone(), stroke));
        }
        let length = delta.length() * proj.scale;
        let mid = points[10];
        if let Line::Support(team) = line {
            if length < 44. {
                continue;
            }
            pen.circle_filled(mid, 13., INK_DEEP);
            pen.circle_stroke(mid, 12., (2., team));
            pen.text(
                mid,
                egui::Align2::CENTER_CENTER,
                "+2",
                egui::FontId::proportional(13.),
                PARCHMENT,
            );
            continue;
        }
        if arrow {
            let i = leg.arrow_index(proj.scale);
            let dir = (points[i + 1] - points[i - 1]).normalized();
            let side = dir.rot90();
            let size = (length * 0.2).min(10.);
            let tip = points[i] + dir * size;
            let near = points[i] - dir * size * 0.7;
            let head = vec![near + side * size * 0.78, tip, near - side * size * 0.78];
            if line == Line::March {
                pen.add(Shape::line(head.clone(), (5., shadow)));
                pen.add(Shape::line(head, (3., light)));
            } else {
                pen.add(Shape::convex_polygon(head, light, (1., shadow)));
            }
        }
        if sea && length > 132. {
            if let Some(sheet) = sheet {
                pen.circle_filled(mid, 14., INK_DEEP);
                pen.circle_stroke(mid, 14., (1., GOLD));
                symbols::piece(&pen, sheet, 7, mid, 22.);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn province_wash_follows_the_live_map_without_rebuilding_the_world() {
        let ctx = egui::Context::default();
        let board = Board::world(&sim::load_empire_data()).unwrap();
        let position = Position::new(&board, sim::conquest::Starts::Historical, 1);
        let human = EmpireId("french".into());
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(850., 500.));
        let mut atlas = Atlas::default();
        let frame = |atlas: &mut Atlas, time, scope: &str, selected, instant| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    atlas.show(
                        &mut ui.new_child(egui::UiBuilder::new().id_salt(scope)),
                        rect,
                        &board,
                        &position,
                        &human,
                        None,
                        Some(selected),
                        &Routes::default(),
                        |_| false,
                        instant,
                        None,
                    );
                },
            )
            .drop_without_applying_deltas();
            let (_, shades, _) = atlas.highlight.key.as_ref().unwrap();
            assert!(!atlas.highlight.mesh.indices.is_empty());
            ["gaul", "italy", "rhine"].map(|id| {
                let shade = shades[world().iter().position(|r| r.id == id).unwrap()];
                (shade.edge.a(), shade.fill.a())
            })
        };
        let start = frame(&mut atlas, 0., "globe", "gaul", false);
        let land = Arc::clone(&atlas.chart.mesh);
        assert_eq!(start[0], (255, 28));
        // A new map has its own identity. Steady input must not restart a wash.
        let italy = frame(&mut atlas, 0.01, "atlas", "italy", false);
        assert_eq!(italy, [(0, 0), (255, 28), (0, 0)]);
        let first = frame(&mut atlas, 0.02, "atlas", "rhine", false);
        assert_eq!(first[2], (46, 0));
        let mid = frame(&mut atlas, 0.11, "atlas", "rhine", false);
        assert!(mid[1].0 < first[1].0 && mid[2].0 > first[2].0);
        let peak = frame(&mut atlas, 0.15, "atlas", "rhine", false);
        assert_eq!(peak[1], (0, 0));
        let end = frame(&mut atlas, 0.201, "atlas", "rhine", false);
        assert!(peak[2].1 > end[2].1);
        assert_eq!(end[2], (255, 51));
        assert!(Arc::ptr_eq(&land, &atlas.chart.mesh));

        // Rapid retargeting leaves at most one outgoing province. Both
        // shortcuts to instant selection cancel any unfinished tint.
        frame(&mut atlas, 0.21, "atlas", "gaul", false);
        frame(&mut atlas, 0.24, "atlas", "italy", false);
        let fast = frame(&mut atlas, 0.27, "atlas", "italy", false);
        assert!(fast[1].0 > 0 && fast.iter().filter(|p| p.0 > 0).count() <= 2);
        crate::ui::motion::set_reduced(&ctx, true);
        assert_eq!(frame(&mut atlas, 0.28, "atlas", "italy", false), italy);
        crate::ui::motion::set_reduced(&ctx, false);
        assert_eq!(frame(&mut atlas, 0.29, "atlas", "gaul", true), start);
    }

    #[test]
    fn pacific_lanes_are_short_in_both_directions() {
        let board = sim::conquest::Board::world(&sim::load_empire_data()).unwrap();
        for (id, province) in board.provinces() {
            let a = region(id).unwrap().pin;
            for (destination, route) in &province.routes {
                let b = region(destination).unwrap().pin;
                let shift = across_pacific(a, b);
                assert_eq!(shift, -across_pacific(b, a));
                assert!((b.x - a.x - shift).abs() <= WORLD.x / 2.);
                let forward = Leg::new(&board, id, destination);
                let reverse = Leg::new(&board, destination, id);
                for t in [0., 0.25, 0.5, 0.75, 1.] {
                    assert!(forward.at(t).distance(reverse.at(1. - t) - vec2(shift, 0.)) < 0.001);
                }
                if shift != 0. {
                    assert_eq!(*route, Route::Sea);
                }
            }
        }
        assert_ne!(
            across_pacific(region("japan").unwrap().pin, region("west").unwrap().pin),
            0.
        );
    }

    #[test]
    fn both_zoom_levels_share_edges_and_paint_each_frontier_once() {
        let mut shades: Vec<_> = world()
            .iter()
            .map(|_| Paint {
                fill: Color32::WHITE,
                edge: Color32::BLACK,
                weight: 0,
            })
            .collect();
        let key = |v: &Ink| (v.at.x.to_bits(), v.at.y.to_bits());
        for detailed in [false, true] {
            let mut edges = std::collections::HashMap::new();
            for (owner, region) in world().iter().enumerate() {
                for island in &region.islands {
                    let ring = if detailed {
                        &island.detail
                    } else {
                        &island.overview
                    };
                    assert!(ring.len() >= 3);
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        assert!(a.normal.is_finite());
                        assert_ne!(key(a), key(b));
                        assert!(edges.insert((key(a), key(b)), (owner, a)).is_none());
                    }
                }
            }
            let mut shared = 0;
            for (&(a, b), &(owner, start)) in &edges {
                let opposite = edges.get(&(b, a));
                assert_eq!(start.neighbor, opposite.map(|&(id, _)| id));
                if let Some(&(other, end)) = opposite {
                    shared += 1;
                    assert_ne!(owner, other);
                    assert_ne!(start.draws(owner, &shades), end.draws(other, &shades));
                    shades[owner].weight = 4;
                    assert!(start.draws(owner, &shades));
                    assert!(!end.draws(other, &shades));
                    shades[owner].weight = 0;
                }
            }
            assert!(shared > 0);
        }
    }

    #[test]
    fn rendered_area_matches_the_hit_polygon_on_every_island() {
        // Source coordinates are in hundredths. Twice the area in that grid is exact.
        let cross = |a: Pos2, b: Pos2| {
            let grid = |v: f32| (v * 100.).round() as i64;
            grid(a.x) * grid(b.y) - grid(a.y) * grid(b.x)
        };
        for region in world() {
            for island in &region.islands {
                let ring = &island.border;
                assert_eq!(island.faces.len(), (ring.len() - 2) * 3);
                let area: i64 = ring
                    .iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(|(&a, &b)| cross(a, b))
                    .sum();
                let triangles: i64 = island
                    .faces
                    .chunks_exact(3)
                    .map(|f| {
                        let a = ring[usize::from(f[0])];
                        let b = ring[usize::from(f[1])];
                        let c = ring[usize::from(f[2])];
                        (cross(a, b) + cross(b, c) + cross(c, a)).abs()
                    })
                    .sum();
                assert_eq!(area, triangles, "{}", region.id);
            }
        }
    }
}
