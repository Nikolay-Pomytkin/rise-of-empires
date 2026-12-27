//! Projected coastlines and province divisions adapted from Natural Earth 5.1.2
//! (public domain), via the project's world-openings review map. world.json stores
//! the pin and simple clockwise rings in 1440 × 612 chart coordinates. Each ring
//! was ear-clipped offline, so even the browser never triangulates a continent.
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
    normals: Vec<Vec2>,
    faces: Vec<u16>,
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
                        let n = border.len();
                        let normals = (0..n)
                            .map(|i| {
                                let a = border[i] - border[(i + n - 1) % n];
                                let b = border[(i + 1) % n] - border[i];
                                let m = (a.normalized() + b.normalized()).rot90() * 0.5;
                                // Limit the miter at sharp headlands.
                                m / m.length_sq().max(0.52)
                            })
                            .collect();
                        Island {
                            bounds: Rect::from_points(&border),
                            border,
                            normals,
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
    key: Option<(Projection, Vec<Paint>)>,
    mesh: Arc<Mesh>,
}

#[derive(PartialEq)]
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
    ) {
        let shades: Vec<_> = pins
            .iter()
            .enumerate()
            .map(|(i, pin)| {
                let illuminated = pin.selected || hover == Some(i);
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
                let fill = if relief {
                    match pin.owner {
                        Some(team) => {
                            theme::with_alpha(team, if projection.scale < 1.8 { 200 } else { 173 })
                        }
                        None if illuminated => theme::with_alpha(GOLD_BRIGHT, 60),
                        None => Color32::TRANSPARENT,
                    }
                } else {
                    pin.owner.unwrap_or(Color32::from_rgb(137, 133, 103))
                };
                Paint { fill, edge, weight }
            })
            .collect();

        let key = (projection, shades);
        if self.key.as_ref() != Some(&key) {
            // Reuse our buffers during camera motion. If the renderer still owns
            // the old frame, a fresh mesh avoids cloning geometry about to be cleared.
            if Arc::get_mut(&mut self.mesh).is_none() {
                self.mesh = Arc::default();
            }
            let mesh = Arc::make_mut(&mut self.mesh);
            mesh.indices.clear();
            mesh.vertices.clear();
            build(mesh, projection, &key.1);
            self.key = Some(key);
        }
        p.add(Shape::mesh(Arc::clone(&self.mesh)));
    }
}

fn build(mesh: &mut Mesh, proj: Projection, shades: &[Paint]) {
    let visible = Rect::from_min_max(proj.inverse(proj.rect.min), proj.inverse(proj.rect.max))
        .expand(8. / proj.scale);
    let mut sheets: Vec<_> = world()
        .iter()
        .zip(shades)
        .flat_map(|(r, style)| {
            r.islands
                .iter()
                .filter(|island| visible.intersects(island.bounds))
                .map(move |island| (island, style))
        })
        .collect();

    let corners: usize = sheets.iter().map(|(island, _)| island.border.len()).sum();
    mesh.reserve_vertices(corners * 7);
    mesh.reserve_triangles(corners * 9);
    for (island, style) in &sheets {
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

    // Draw highlighted outlines last, independent of province ordering.
    sheets.sort_by_key(|(_, style)| style.weight);
    for (island, style) in sheets {
        let s = 0.26 + 0.19 * f32::from(style.weight);
        ribbon(
            mesh,
            proj,
            island,
            &[
                (-s - 1.65, Color32::TRANSPARENT),
                (-s - 0.35, Color32::from_black_alpha(145)),
                (-s, style.edge),
                (s, style.edge),
                (s + 0.35, Color32::from_black_alpha(125)),
                (s + 1.5, Color32::TRANSPARENT),
            ],
        );
    }
}

fn ribbon(mesh: &mut Mesh, proj: Projection, island: &Island, stops: &[(f32, Color32)]) {
    let stride = stops.len() as u32;
    let first = mesh.vertices.len() as u32;
    let mut prev = first + (island.border.len() as u32 - 1) * stride;
    for (&pt, &normal) in island.border.iter().zip(&island.normals) {
        let base = mesh.vertices.len() as u32;
        let screen = proj.project(pt);
        for &(offset, tint) in stops {
            mesh.colored_vertex(screen + normal * offset, tint);
        }
        for i in 0..stride - 1 {
            let a = prev + i;
            let b = base + i;
            mesh.add_triangle(a, b, b + 1);
            mesh.add_triangle(a, b + 1, a + 1);
        }
        prev = base;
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
#[derive(Clone, Copy, PartialEq)]
enum Line {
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
    target: Option<&str>,
    sheet: Option<egui::TextureId>,
) {
    let leg = |from: &str, to: &str, kind: Line, active: bool| {
        if let (Some(a), Some(b)) = (region(from), region(to)) {
            route(
                p,
                proj,
                a.pin,
                b.pin,
                board.provinces()[from].routes[to],
                kind,
                active,
                sheet,
            );
        }
    };
    for (to, forecast) in &options.attacks {
        let e = &forecast.battle.expedition;
        let active = Some(to.as_str()) == target;
        leg(
            &e.from,
            to,
            if forecast.battle.defending {
                Line::Invasion
            } else {
                Line::Attack
            },
            active,
        );
        if active {
            for id in &e.attacking_support {
                leg(id, to, Line::Support(color(&e.attacker)), true);
            }
            if let sim::conquest::Target::Rival { owner, .. } = &e.target {
                for id in &e.defending_support {
                    leg(id, to, Line::Support(color(owner)), true);
                }
            }
        }
    }
    for (to, path) in &options.moves {
        let active = Some(to.as_str()) == target;
        if active || path.len() == 2 {
            for pair in path.windows(2) {
                leg(&pair[0], &pair[1], Line::March, active);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn route(
    p: &Painter,
    proj: Projection,
    from: Pos2,
    to: Pos2,
    kind: Route,
    line: Line,
    active: bool,
    sheet: Option<egui::TextureId>,
) {
    let wrap = across_pacific(from, to);
    let delta = to - from - vec2(wrap, 0.);
    let sea = kind == Route::Sea;
    let lift = if sea {
        (delta.length() * 0.16).clamp(6., 56.)
    } else {
        0.
    };
    let weight = if active { 4. } else { 2. };
    let light = match line {
        Line::Attack if active => Color32::from_rgb(255, 212, 99),
        Line::Attack => PARCHMENT,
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
                proj.project(from + delta * t + vec2(shift, -4. * lift * t * (1. - t)))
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
        if length < 44. {
            continue;
        }
        let mid = points[10];
        if let Line::Support(team) = line {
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
        let i = if sea && length > 155. { 17 } else { 13 };
        let dir = (points[i + 1] - points[i - 1]).normalized();
        let side = dir.rot90();
        let size = if active { 10. } else { 7. };
        let tip = points[i] + dir * size;
        let near = points[i] - dir * size * 0.7;
        let arrow = vec![near + side * size * 0.78, tip, near - side * size * 0.78];
        if line == Line::March {
            pen.add(Shape::line(arrow.clone(), (5., shadow)));
            pen.add(Shape::line(arrow, (3., light)));
        } else {
            pen.add(Shape::convex_polygon(arrow, light, (1., shadow)));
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
    fn pacific_lanes_are_short_in_both_directions() {
        let board = sim::conquest::Board::world(&sim::load_empire_data()).unwrap();
        for (id, province) in board.provinces() {
            let a = region(id).unwrap().pin;
            for (destination, route) in &province.routes {
                let b = region(destination).unwrap().pin;
                let shift = across_pacific(a, b);
                assert_eq!(shift, -across_pacific(b, a));
                assert!((b.x - a.x - shift).abs() <= WORLD.x / 2.);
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
    fn rendered_area_matches_the_hit_polygon_on_every_island() {
        // Source coordinates are in tenths. Twice the area in that grid is exact.
        let cross = |a: Pos2, b: Pos2| {
            let grid = |v: f32| (v * 10.).round() as i64;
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
