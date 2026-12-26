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
    ) {
        let shades: Vec<_> = pins
            .iter()
            .enumerate()
            .map(|(i, pin)| {
                let illuminated = pin.selected || hover == Some(i);
                let (edge, weight) = if illuminated {
                    (GOLD_BRIGHT, 3)
                } else if pin.home || pin.source {
                    (GOLD, 2)
                } else if pin.adjacent {
                    (GOLD_DIM.lerp_to_gamma(GOLD_BRIGHT, 0.52), 1)
                } else {
                    (Color32::from_rgb(48, 54, 50), 0)
                };
                let neutral = if i % 2 == 0 {
                    Color32::from_rgb(137, 133, 103)
                } else {
                    Color32::from_rgb(125, 130, 106)
                };
                let bright = if illuminated {
                    0.28
                } else if pin.adjacent {
                    0.13
                } else {
                    0.
                };
                Paint {
                    fill: pin
                        .owner
                        .unwrap_or(neutral)
                        .lerp_to_gamma(PARCHMENT, bright),
                    edge,
                    weight,
                }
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
    // Each corner has a 2-stop shore, the fill, and a 4-stop border.
    mesh.reserve_vertices(corners * 7);
    mesh.reserve_triangles(corners * 9);

    // Coastal shallows go behind *all* regions, so no glow bleeds across a land border.
    for (island, _) in &sheets {
        ribbon(
            mesh,
            proj,
            island,
            &[
                (0., Color32::from_rgb(66, 109, 115)),
                (5.5, Color32::TRANSPARENT),
            ],
        );
    }
    for (island, style) in &sheets {
        let start = mesh.vertices.len() as u32;
        for &pt in &island.border {
            let shade = ((pt.y + pt.x * 0.09) / 720.).clamp(0., 1.);
            let color = style.fill.lerp_to_gamma(INK, 0.24 * shade);
            mesh.colored_vertex(proj.project(pt), color);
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
                (-s - 1.1, Color32::TRANSPARENT),
                (-s, style.edge),
                (s, style.edge),
                (s + 0.85, Color32::TRANSPARENT),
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

pub(super) fn sea(ui: &egui::Ui, p: &Painter, proj: Projection) {
    let r = proj.rect;
    let mut wash = Mesh::default();
    wash.colored_vertex(r.center(), Color32::from_rgb(31, 67, 82));
    for corner in [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ] {
        wash.colored_vertex(corner, Color32::from_rgb(9, 25, 39));
    }
    for i in 1..=4 {
        wash.add_triangle(0, i, 1 + i % 4);
    }
    p.add(Shape::mesh(wash));

    let grid = Color32::from_rgba_unmultiplied(134, 193, 202, 25);
    let pole = proj.project(pos2(720., 356.));
    for meridian in -6..=6 {
        let points = (0..=24)
            .map(|i| {
                let y = egui::lerp(r.y_range(), i as f32 / 24.);
                let lat = ((y - pole.y) / (375. * proj.scale)).clamp(-1., 1.);
                let x = pole.x + meridian as f32 * 120. * proj.scale * (1. - 0.26 * lat * lat);
                pos2(x, y)
            })
            .collect();
        p.add(Shape::line(points, Stroke::new(0.75, grid)));
    }
    for latitude in -6..=6 {
        let y = pole.y + latitude as f32 * 80. * proj.scale;
        let weight = if latitude == 0 { 1.4 } else { 0.75 };
        p.hline(r.x_range(), y, Stroke::new(weight, grid));
    }

    for (at, name) in [
        (pos2(150., 362.), "Pacific"),
        (pos2(558., 234.), "Atlantic"),
        (pos2(1008., 429.), "Indian Ocean"),
    ] {
        let pt = proj.project(at);
        if !r.contains(pt) {
            continue;
        }
        let tint = Color32::from_rgb(86, 127, 144);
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

pub(super) fn route(
    p: &Painter,
    proj: Projection,
    from: Pos2,
    to: Pos2,
    kind: Route,
    active: bool,
) {
    let wrap = across_pacific(from, to);
    let delta = to - from - vec2(wrap, 0.);
    let sea = kind == Route::Sea;
    let lift = if sea {
        (delta.length() * 0.16).clamp(6., 56.)
    } else {
        0.
    };
    let weight = if active { 2.25 } else { 1.45 };
    let light = if active {
        Color32::from_rgb(255, 239, 179)
    } else {
        GOLD_BRIGHT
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
        pen.add(Shape::line(
            points.clone(),
            Stroke::new(weight + 1.8, INK_DEEP.gamma_multiply(0.65)),
        ));
        let stroke = Stroke::new(weight, light);
        if sea {
            pen.extend(Shape::dashed_line(&points, stroke, 6., 3.5));
        } else {
            pen.add(Shape::line(points, stroke));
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
