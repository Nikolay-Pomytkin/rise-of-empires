//! Particles and light anchored to the uncropped paintings. Time is in seconds.
//! Rebuilding from time and stable samples also lets two scenes crossfade independently.

use super::Scene;
use bevy_egui::egui::{self, vec2, Color32, Mesh, Pos2, Shape, Vec2};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

pub(super) fn paint(
    painter: &egui::Painter,
    rect: egui::Rect,
    scene: Scene,
    time: f32,
    opacity: f32,
) {
    if opacity <= 0.0 || !rect.is_positive() {
        return;
    }
    // The harbor and the cloud shadows were traced at 1500 units across.
    let mut layer = Layer {
        mesh: Mesh::default(),
        origin: rect.min,
        scale: rect.width() / 1500.0,
        pixel: 1.0 / painter.pixels_per_point(),
        opacity,
    };
    // Reserve the usual frame in one allocation per buffer. Even the
    // densest reflections only need a few thousand small triangles.
    let capacity = match scene {
        Scene::Thebes | Scene::Terrace => 2048,
        Scene::Rome => 3072,
        Scene::Harbor => 6144,
        Scene::Express => 8192,
        Scene::Lantern => 9216,
    };
    layer.mesh.reserve_vertices(capacity);
    layer.mesh.reserve_triangles(capacity);
    if matches!(scene, Scene::Thebes | Scene::Rome | Scene::Harbor) {
        layer.sunlight(time);
    }
    if !matches!(scene, Scene::Harbor) {
        layer.scale = rect.width() / 1050.0;
    }
    match scene {
        Scene::Thebes => layer.thebes(time),
        Scene::Rome => layer.rome(time),
        Scene::Lantern => layer.lantern(time, painter),
        Scene::Harbor => layer.harbor(time),
        Scene::Express => layer.express(time),
        Scene::Terrace => layer.terrace(time),
    }
    painter.add(Shape::mesh(layer.mesh));
}

fn ease(x: f32) -> f32 {
    let u = x.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn pulse(wave: f32, sharpness: i32) -> f32 {
    (0.5 + 0.5 * wave).powi(sharpness)
}

fn random() -> impl FnMut() -> f32 {
    let mut seed = 1492_u32;
    move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16_777_216.0
    }
}

struct Sample {
    u: f32,
    v: f32,
    phase: f32,
    size: f32,
    drift: f32,
    rate: f32,
}

static MOTES: LazyLock<[Sample; 103]> = LazyLock::new(|| {
    let mut rand = random();
    std::array::from_fn(|_| Sample {
        u: rand(),
        v: rand(),
        phase: TAU * rand(),
        size: rand(),
        drift: rand(),
        rate: rand(),
    })
});

// The repeated last point closes each triangle fan.
static CIRCLE: LazyLock<[Vec2; 33]> =
    LazyLock::new(|| std::array::from_fn(|i| Vec2::angled(i as f32 * TAU / 32.0)));

const PEARL: u32 = 0xfffff3;

struct Layer {
    mesh: Mesh,
    origin: Pos2,
    scale: f32,
    pixel: f32,
    opacity: f32,
}

impl Layer {
    fn at(&self, point: Vec2) -> Pos2 {
        self.origin + point * self.scale
    }

    fn tint(&self, rgb: u32, alpha: f32) -> Color32 {
        let [_, r, g, b] = rgb.to_be_bytes();
        Color32::from_rgb(r, g, b).gamma_multiply(alpha * self.opacity)
    }

    // A center vertex fading to a transparent rim gives a radial gradient
    // without a texture upload or a separate draw call for each particle.
    fn glow(&mut self, at: Vec2, radii: Vec2, angle: f32, rgb: u32, alpha: f32) {
        if alpha * self.opacity < 0.004 {
            return;
        }
        let center = self.at(at);
        let axis = Vec2::angled(angle) * self.scale;
        let x = axis * radii.x;
        let y = axis.rot90() * radii.y;
        let steps = if radii.min_elem() > 40.0 {
            32
        } else if radii.min_elem() > 8.0 {
            16
        } else {
            8
        };
        let base = self.mesh.vertices.len() as u32;
        self.mesh.colored_vertex(center, self.tint(rgb, alpha));
        for p in CIRCLE.iter().step_by(32 / steps) {
            self.mesh
                .colored_vertex(center + x * p.x + y * p.y, Color32::TRANSPARENT);
        }
        for i in 1..=steps as u32 {
            self.mesh.add_triangle(base, base + i, base + i + 1);
        }
    }

    // Keep subpixel highlights soft as they cross pixel boundaries. Widen
    // the support of the gradient and reduce its opacity by the same area.
    fn dot(&mut self, at: Vec2, radii: Vec2, angle: f32, rgb: u32, alpha: f32) {
        let size = radii * 1.7;
        let visible = size.max(Vec2::splat(1.1 * self.pixel / self.scale));
        let coverage = size.x * size.y / (visible.x * visible.y);
        self.glow(at, visible, angle, rgb, alpha * coverage);
    }

    fn halo(&mut self, x: f32, y: f32, radius: f32, rgb: u32, alpha: f32) {
        self.glow(vec2(x, y), Vec2::splat(radius), 0.0, rgb, alpha);
    }

    fn glint(&mut self, at: Vec2, r: f32, alpha: f32) {
        self.glow(at, Vec2::splat(2.75 * r), 0.0, 0xffc863, alpha * 0.68);
        self.dot(at, vec2(r, 0.086 * r), -0.15, PEARL, alpha * 0.64);
        self.dot(at, vec2(0.61 * r, 0.055 * r), 1.39, PEARL, alpha * 0.6);
        self.dot(at, Vec2::splat(r * 0.196), 0.0, PEARL, alpha);
    }

    fn beam(&mut self, t: f32, center: Vec2, size: Vec2, slant: f32, count: usize) {
        for m in &MOTES[..count] {
            let u = (m.u + t * (0.02 + 0.017 * m.rate)).rem_euclid(1.0);
            let v = (m.v - t * (0.016 + 0.01 * m.size)).rem_euclid(1.0);
            let at = center
                + vec2(
                    (u - 0.5) * size.x + (v - 0.5) * slant + 4.0 * (t * 0.58 + m.phase).sin(),
                    (v - 0.5) * size.y + 5.0 * (t * 0.38 + m.phase).sin(),
                );
            let alpha = (PI * u).sin()
                * (PI * v).sin()
                * (0.5 + 0.45 * (t * 1.2 + m.phase).cos())
                * (0.75 + 0.2 * m.size);
            let r = Vec2::splat(0.26 + 0.78 * m.size);
            self.glow(at, r * 3.6, 0.0, 0xffe3a0, alpha * 0.11);
            self.dot(at, r, 0.0, 0xfff0c1, alpha);
        }
    }

    fn sunlight(&mut self, t: f32) {
        // A moving, oblique band of high cloud and a slower patch of sun.
        let start = vec2((t * 39.0 + 915.0).rem_euclid(3000.0) - 1260.0, 610.0);
        let span = vec2(1220.0, -385.0);
        for (d, alpha) in [
            (0.0, 0.0),
            (0.22, 0.035),
            (0.48, 0.132),
            (0.68, 0.088),
            (1.0, 0.0),
        ] {
            let point = start + span * d;
            let tint = self.tint(0x21304f, alpha);
            let i = self.mesh.vertices.len() as u32;
            self.mesh
                .colored_vertex(self.at(point + span.rot90()), tint);
            self.mesh
                .colored_vertex(self.at(point - span.rot90()), tint);
            if d > 0.0 {
                self.mesh.add_triangle(i - 2, i - 1, i);
                self.mesh.add_triangle(i, i - 1, i + 1);
            }
        }
        let sun = 0.49 + 0.24 * (t * 0.37).cos() + 0.25 * (t * 0.17).sin();
        self.halo(685.0, 365.0, 448.0, 0xffda8c, 0.14 * sun);
    }

    fn thebes(&mut self, t: f32) {
        let k = pulse((t * 0.43 + 0.9).sin(), 3);
        self.halo(753.0, 41.0, 45.0, 0xffbf54, 0.12 + 0.18 * k);
        self.glint(vec2(746.5, 42.0), 4.3 + 5.0 * k, 0.39 + 0.6 * k);
        self.halo(651.0, 355.0, 20.0, 0xffce72, 0.13 + 0.12 * (t * 0.98).cos());
        self.glint(
            vec2(644.0, 343.0),
            4.8,
            0.11 + 0.78 * pulse((0.72 * t).cos(), 4),
        );
        self.water(t, &NILE, 0.49, 1.0);
        self.beam(t, vec2(353.0, 320.0), vec2(168.0, 500.0), -114.0, 62);

        // Dust raised at the feet of the procession.
        for m in &MOTES[..12] {
            let v = (m.phase * 0.39 + t / (11.0 + m.size * 6.0)).fract();
            let at = vec2(
                465.0 + m.u * 326.0 + v * 58.0,
                526.0 - 32.0 * v + m.drift * 11.0,
            );
            let size = vec2(1.0, 0.25 + v * 0.22) * (36.0 + 29.0 * m.drift);
            self.glow(at, size, 0.0, 0xffe0ac, (PI * v).sin() * 0.103);
        }
    }

    fn rome(&mut self, t: f32) {
        // Separate ballistic arcs for water from the spout and splashes in the basin.
        for m in MOTES.iter() {
            let p = (m.u + 1.75 * t).fract();
            let x = 349.6 + (10.0 + m.v * 12.0) * p + m.phase.sin() * 1.5;
            let y = 496.0 - 7.0 * p + (46.0 + m.rate * 9.0) * p * p;
            if y < 542.0 {
                let size = vec2(1.0, 1.1 + 1.9 * p) * (0.26 + 0.58 * m.drift);
                self.dot(
                    vec2(x, y),
                    size,
                    -0.24,
                    PEARL,
                    (0.35 + m.size * 0.62) * (PI * p).sin(),
                );
            }
            let d = (m.u + 2.46 * t).fract();
            let splash = vec2(
                359.0 + m.phase.sin() * (4.0 + 21.0 * d),
                541.0 - 36.0 * m.rate * d * (1.0 - d),
            );
            self.dot(
                splash,
                Vec2::splat(0.26 + 0.54 * m.drift),
                0.0,
                0xebf7ff,
                0.78 * (d * PI).sin(),
            );
        }
        self.glow(
            vec2(361.0, 537.0),
            vec2(19.0, 8.2),
            0.0,
            0xddf7ff,
            0.16 + 0.07 * (t * 2.9).sin(),
        );
        self.beam(t, vec2(358.0, 386.0), vec2(155.0, 366.0), -134.0, 29);

        for m in &MOTES[..25] {
            let p = (m.u + t / (7.2 + 4.0 * m.drift)).fract();
            let angle = m.phase + t * (1.21 + 0.67 * m.rate);
            let at = vec2(
                453.0 + 537.0 * m.v - 74.0 * p + 13.0 * angle.sin(),
                189.0 + 96.0 * m.size + p * 264.0 + 6.0 * angle.cos(),
            );
            let turn = (angle * 2.45).cos();
            let size = vec2(1.0, 0.12 + 0.68 * turn.abs()) * (1.23 + 1.57 * m.size);
            let rgb = if turn > 0.0 { 0xd65b42 } else { 0x8b2630 };
            self.dot(
                at,
                size,
                0.28 + (angle * 1.17).sin(),
                rgb,
                0.86 * ease(p / 0.15) * ease((1.0 - p) / 0.15),
            );
        }
        self.glint(vec2(889.0, 249.0), 4.7, 0.8 * pulse((0.8 * t).cos(), 6));
        self.glint(vec2(787.0, 396.0), 5.0, 0.7 * pulse((1.14 * t).sin(), 5));
    }

    fn lantern(&mut self, t: f32, painter: &egui::Painter) {
        let burn =
            0.54 + 0.135 * (t * 2.6).sin() + 0.1 * (t * 1.05).sin() + 0.07 * (6.21 * t).sin();
        self.halo(424.0, 166.0, 84.0, 0xff8731, 0.42 * burn);
        self.halo(423.0, 175.0, 34.0, 0xfff090, 0.62 * burn);
        self.halo(420.0, 199.0, 13.0, 0xff9c38, 0.7 * burn);
        self.glow(
            vec2(423.0, 202.0),
            vec2(2.4, 4.92),
            0.13 * (5.0 * t).sin(),
            0xffffc1,
            burn,
        );
        self.glow(
            vec2(424.0, 483.0),
            vec2(12.0, 24.0),
            0.0,
            0xffb456,
            burn * 0.28,
        );
        self.water(t, &CANAL, 1.0, 1.0);
        for (x, y) in [
            (534, 88),
            (601, 58),
            (647, 33),
            (681, 19),
            (481, 105),
            (594, 66),
        ] {
            let d = (0.65 * t + x as f32 * 0.514).fract();
            let at = vec2(x as f32 - 0.5 * d, y as f32 + 173.0 * d * d);
            self.dot(
                at,
                vec2(0.5, 0.5 + 2.15 * d),
                0.0,
                0xe5efff,
                0.72 * (1.0 - d),
            );
        }
        for m in &MOTES[..17] {
            let d = (m.u + t / (3.7 + 3.0 * m.drift)).fract() / 0.39;
            if d < 1.0 {
                let at = self.at(vec2(657.0 + m.v * 370.0, 422.0 + m.size * 64.0));
                let color = self.tint(0xe5efff, 0.41 * (1.0 - d).powi(2));
                painter.add(Shape::ellipse_stroke(
                    at,
                    vec2(1.0 + 15.0 * d, 0.38 + 3.0 * d) * self.scale,
                    (0.7 * self.scale, color),
                ));
            }
        }
    }

    fn express(&mut self, time: f32) {
        // Wheel, valve and stack. A bank of steam rises, curls to the left,
        // and dissipates. Smaller lobes turn with it to break up the edges.
        #[rustfmt::skip]
        let banks = [
            (0.0, vec2(707.0, 441.0), vec2(-98.0, -50.0), 44.0, 23, 3.7, 0.27),
            (1.0, vec2(658.0, 423.0), vec2(-42.0, -83.0), 41.0, 17, 4.2, 0.19),
            (3.0, vec2(835.0, 212.0), vec2(-80.0, -106.0), 38.0, 21, 6.4, 0.115),
        ];
        let colors = [0xfff2d7, 0xf1e5d1, 0xe0e0de];
        for (i, (delay, source, drift, radius, n, period, opacity)) in banks.into_iter().enumerate()
        {
            let t = time + delay;
            let strength = opacity * (0.65 + 0.31 * (t * 0.93 + i as f32).sin());
            for (j, m) in MOTES[42..42 + n].iter().enumerate() {
                let age = (t / (period * (1.0 + 0.34 * m.drift)) + m.u).fract();
                let alpha = strength * ease(age / 0.18) * ease((1.0 - age) / 0.88);
                if alpha < 0.008 {
                    continue;
                }
                let (s, c) = (m.phase + 4.0 * age).sin_cos();
                let at = source
                    + vec2(
                        drift.x * (1.0 - (1.0 - age).powf(1.4))
                            + (6.0 + 9.0 * age) * s
                            + 13.0 * (m.v - 0.5),
                        drift.y * age * (1.0 + 0.4 * m.drift) + 7.0 * c,
                    );
                let r = radius * (0.27 + age * 0.99) * (0.89 + m.size * 0.48);
                let color = colors[(i + usize::from(j % 7 == 0)) % 3];
                self.halo(at.x, at.y, r * 0.91, color, alpha * 0.84);
                for lobe in &MOTES[i * 8..i * 8 + 8] {
                    let dir = Vec2::angled(m.phase + lobe.phase + 0.89 * age);
                    let center = at + dir * (0.18 + 0.38 * lobe.v) * r;
                    let size = r * (0.27 + 0.16 * lobe.size);
                    self.halo(center.x, center.y, size, color, alpha * 0.42);
                }
            }
        }
        self.beam(time, vec2(772.0, 166.0), vec2(128.0, 273.0), -186.0, 93);
        self.glow(
            vec2(786.0, 155.0),
            vec2(149.0, 35.8),
            -0.9,
            0xffda88,
            0.083 + 0.04 * (time * 0.49).cos(),
        );
        self.glint(
            vec2(802.0, 272.0),
            5.0,
            0.64 * pulse((time * 0.83).sin(), 6),
        );
    }

    fn terrace(&mut self, t: f32) {
        #[rustfmt::skip]
        const WINDOWS: [(i32, i32); 26] = [
            (641, 284), (645, 264), (661, 254), (656, 208), (651, 313), (701, 278), (692, 250),
            (682, 315), (639, 321), (609, 369), (483, 361), (531, 328), (570, 382), (579, 358),
            (718, 362), (743, 358), (746, 347), (759, 398), (774, 392), (810, 404), (817, 398),
            (865, 406), (863, 386), (939, 414), (950, 424), (833, 383),
        ];
        self.water(t, &EAST_RIVER, 0.64, 0.8);
        for ((x, y), m) in WINDOWS.into_iter().zip(MOTES.iter()) {
            let p = (t / (25.0 + 15.0 * m.size) + m.u).fract();
            let alpha = ease(p / 0.057) * ease((0.39 - p) / 0.064) * 0.84;
            if alpha < 0.01 {
                continue;
            }
            let at = vec2(x as f32 + 0.55, y as f32 + 1.4);
            let window = egui::Rect::from_center_size(self.at(at), vec2(1.16, 2.6) * self.scale);
            self.mesh
                .add_colored_rect(window, self.tint(0xffdf94, alpha));
            self.glow(at, Vec2::splat(3.5), 0.0, 0xffaf4e, 0.47 * alpha);
        }
        for (i, m) in MOTES[..20].iter().enumerate() {
            let p = (m.drift + t / (12.0 + 4.0 * m.size)).fract();
            let (d, lane, color) = if i % 2 == 1 {
                (p, 3.6, 0xfff8b9)
            } else {
                (1.0 - p, 0.0, 0xef7149)
            };
            let at = vec2(550.0 + 68.0 * d + lane, 325.0 + 124.0 * d);
            let size = vec2(1.0, 1.43) * (0.43 + 0.83 * d);
            self.dot(
                at,
                size,
                -0.5,
                color,
                0.76 * ease(p / 0.09) * ease((1.0 - p) / 0.09),
            );
        }
        self.glint(
            vec2(665.0, 176.0),
            6.0,
            0.16 + 0.49 * pulse((t * 0.46).sin(), 3),
        );
        self.halo(
            985.0,
            239.0,
            89.0,
            0xffb16c,
            0.059 + 0.04 * (0.34 * t).cos(),
        );
        self.beam(t, vec2(344.0, 269.0), vec2(90.0, 467.0), -49.0, 17);
    }

    fn water(&mut self, t: f32, waves: &[Wave], scale: f32, amplitude: f32) {
        for wave in waves {
            let (at, phase) = (wave.at, wave.phase);
            let p = 0.13 * at.x + 0.97 * at.y + t * 1.95 + 0.43 * (t * 0.76 + phase).sin();
            let q = 0.15 * at.x - 1.42 * at.y + t * 1.52 + phase * 0.48;
            let slope = 0.52 * p.sin() + 0.32 * q.cos() + 0.16 * (t * 1.8 + phase).sin();
            if slope.abs() < 0.3 {
                continue;
            }
            let k = ease((slope.abs() - 0.28) / 0.66);
            let alpha = amplitude
                * k
                * if slope > 0.0 {
                    0.27 + 0.61 * wave.light
                } else {
                    0.21
                };
            let color = if slope < 0.0 {
                0x172c49
            } else if wave.light > 0.29 {
                0xffd285
            } else {
                0xd7e6fa
            };
            let center = at
                + vec2(
                    2.3 * (p + phase).cos(),
                    1.22 * (0.29 + wave.depth) * (p - 0.73).sin(),
                ) * scale;
            let r = (0.25 + 0.74 * k) * wave.width * scale;
            self.dot(
                center,
                vec2(r, (0.26 + 0.47 * wave.variation) * scale),
                0.025 * phase.sin(),
                color,
                alpha,
            );
            if slope > 0.71 && wave.light > 0.29 {
                self.dot(
                    center + vec2(0.27 * r, -0.15),
                    vec2(0.48 * r, 0.21 * scale),
                    0.0,
                    PEARL,
                    alpha * 0.91,
                );
            }
        }
    }

    fn harbor(&mut self, t: f32) {
        for wave in HARBOR.iter() {
            let (at, phase) = (wave.at, wave.phase);
            let p = 0.069 * at.x + 1.09 * at.y - t * 1.904
                + 0.63 * (0.024 * at.x + 0.18 * at.y - t * 0.4).sin();
            let q = 0.114 * at.x - 0.65 * at.y + t * 2.03 + 0.21 * phase;
            let slope = 0.48 * p.sin()
                + 0.34 * q.cos()
                + 0.18 * (phase + t * (0.83 + wave.variation * 1.55)).sin();
            let shimmer = ease((slope - 0.16) / 0.82);
            let shade = ease((-slope - 0.23) / 0.73);
            if shimmer < 0.064 && shade < 0.15 {
                continue;
            }
            let center = at
                + vec2(
                    3.4 * (q * 0.55 + phase).sin() + p.sin() * wave.depth * 2.1,
                    (0.54 + wave.depth * 1.63) * (p + phase * 0.3).sin(),
                );
            let w = wave.width * (0.34 + 0.4 * shimmer + 0.23 * shade);
            let h = (0.36 + wave.variation * 0.74)
                * (0.52 + wave.depth * 1.24)
                * (0.8 + 1.18 * shimmer);
            let color = if shade > 0.15 {
                0x183744
            } else if wave.light > 0.57 {
                0xffe09b
            } else if wave.light > 0.27 {
                0xffedc0
            } else {
                0xd6edf0
            };
            let alpha = shade * 0.23 + shimmer * (0.41 + 0.52 * wave.light);
            self.dot(center, vec2(w, h * 0.55), 0.0, color, alpha);
            if shimmer > 0.58 && wave.light > 0.43 {
                self.dot(
                    center,
                    vec2(0.52 * w, 0.42 * h),
                    0.0,
                    0xfffbe2,
                    0.84 * shimmer,
                );
            }
        }
        // Thin, sunlit crests directly underneath the two sails.
        for m in HIGHLIGHTS.iter() {
            let (at, phase, rate) = (m.at, m.phase, m.rate);
            let crest = (at.y * 0.59 + at.x * 0.038 + t * rate * 1.6 + phase.sin() * 0.84).sin();
            let cross = (at.x * 0.104 - at.y * 0.21 - 1.6 * t + 0.8 * phase).cos();
            let k = ease((0.56 * crest + 0.44 * cross - 0.21) / 0.77);
            if k < 0.04 {
                continue;
            }
            let center = at
                + vec2(
                    4.0 * (t * rate * 0.87 + phase).sin(),
                    (1.0 + m.depth) * (t * rate * 1.27 + phase).cos(),
                );
            let size = vec2(m.width * k, 0.57 + m.depth * 0.95);
            self.glow(center, size * 2.0, 0.012, 0xffa837, 0.38 * k);
            self.dot(center, size, 0.035, 0xfff7c3, 0.89 * k);
        }
        self.gulls(t);
        self.beam(t * 0.56, vec2(350.0, 444.0), vec2(290.0, 593.0), -77.0, 62);
    }

    fn gulls(&mut self, t: f32) {
        let flock = [
            (0.0, 17.8, 212.0, 66.0, 41.0, 1.78, 1.6),
            (1.43, 18.35, 210.0, 39.0, 31.0, 2.06, 3.7),
            (2.2, 17.9, 184.0, 56.0, 34.0, 1.94, 4.25),
            (5.3, 19.65, 221.0, 45.0, 20.0, 2.22, 1.72),
            (22.7, 22.4, 167.0, 87.0, 27.0, 2.1, 1.1),
            (25.1, 21.5, 158.0, 63.0, 23.0, 2.27, 2.7),
        ];
        for (delay, duration, base, lift, span, freq, offset) in flock {
            let q = (t + 11.0 - delay).rem_euclid(52.0);
            let u = q / duration;
            if u > 1.0 {
                continue;
            }
            let alpha = ease(u / 0.115) * ease((1.0 - u) / 0.13) * 0.95;
            let bend = (u * PI).sin();
            let beat = ease(((q * 0.86 + offset).sin() + 0.04) * 1.92);
            let phase = TAU * freq * q + 0.29 * (q * 1.8 + offset).sin();
            let center = vec2(
                457.0 + 490.0 * u + 10.0 * (5.4 * u + offset).sin(),
                base - lift * bend
                    + 9.0 * (6.3 * u + offset).sin()
                    + 0.6 * beat * (phase - 0.9).sin(),
            );
            let radius = span * (0.41 + 0.09 * bend);
            let (sr, cr) = (0.24 * (q * 0.72 + offset).cos() + 0.19 * (u * PI).cos()).sin_cos();
            let (sh, ch) = (0.98 + 0.27 * (q * 0.39 + offset).sin()).sin_cos();

            // Project the banked pose. The wrist follows the shoulder with
            // a delay, then the wings level off for a stretch of gliding.
            let point = |forward: f32, side: f32, up: f32| {
                let b = side * cr - up * sr;
                let h = side * sr + up * cr;
                center
                    + vec2(
                        forward * ch - b * sh,
                        -h * 0.983 + (forward * sh + b * ch) * 0.18,
                    ) * radius
            };
            for side in [1.0, -1.0] {
                if side < 0.0 {
                    self.polygon(
                        &[
                            point(-0.41, -0.09, 0.03),
                            point(-0.39, 0.09, 0.028),
                            point(0.12, 0.066, -0.067),
                            point(0.32, 0.0, -0.007),
                            point(0.19, -0.03, 0.094),
                        ],
                        0x575052,
                        alpha,
                    );
                    self.polygon(
                        &[
                            point(-0.23, 0.0, 0.045),
                            point(0.19, 0.0, 0.119),
                            point(0.33, 0.0, 0.044),
                            point(0.09, -0.03, 0.016),
                        ],
                        0xede3c9,
                        alpha,
                    );
                }
                let shoulder = 0.2 + beat * 0.71 * phase.sin() + side * 0.038;
                let wrist = -0.13 + beat * (0.88 * (phase - 0.86).sin() - 0.18 * phase.cos());
                let elbow = Vec2::angled(shoulder) * 0.45;
                let tip =
                    elbow + Vec2::angled(wrist) * (0.55 - beat * 0.095 * phase.cos().max(0.0));
                let p = |f, v: Vec2| point(f, v.x * side, v.y);
                let root = point(0.13, 0.0, 0.032);
                let rear = point(-0.08, 0.0, 0.0);
                let joint = p(0.155, elbow);
                let edge = p(0.045, elbow * 0.56 + tip * 0.44);
                let (dark, light) = if side < 0.0 {
                    (0x675d54, 0xcabda5)
                } else {
                    (0x403e40, 0xa69983)
                };
                self.polygon(
                    &[
                        joint,
                        edge,
                        p(-0.25, tip),
                        p(-0.275, tip * 0.86 + elbow * 0.14),
                        p(-0.12, elbow),
                    ],
                    dark,
                    alpha,
                );
                self.polygon(&[joint, p(-0.12, elbow), rear, root], dark, alpha);
                self.polygon(&[joint, edge, p(0.08, elbow), rear, root], light, alpha);
            }
        }
    }

    fn polygon(&mut self, points: &[Vec2], color: u32, alpha: f32) {
        let ink = self.tint(color, alpha);
        let start = self.mesh.vertices.len() as u32;
        for &p in points {
            self.mesh.colored_vertex(self.at(p), ink);
        }
        for i in 2..points.len() as u32 {
            self.mesh.add_triangle(start, start + i - 1, start + i);
        }
    }
}

// Sample the hand-traced waterlines once, including the hole around the
// harbor skiff and oar. Test both sides of each wave's vertical excursion
// and shorten near-shore crests to leave room for their horizontal drift.
type Shore = &'static [&'static [(i32, i32)]];

#[rustfmt::skip]
const BASIN: Shore = &[
    &[(1019, 647), (1090, 643), (1200, 646), (1326, 648), (1368, 644), (1373, 636), (1391, 608),
      (1430, 604), (1500, 605), (1500, 844), (1431, 844), (1275, 814), (1166, 789), (1107, 768),
      (1099, 751), (1106, 734), (1087, 726), (1051, 727), (1030, 738)],
    &[(1289, 684), (1333, 681), (1348, 662), (1394, 658), (1407, 653), (1446, 663), (1468, 661),
      (1499, 685), (1500, 751), (1450, 751), (1373, 747), (1331, 737), (1312, 750), (1307, 745),
      (1317, 729), (1304, 719)],
    &[(885, 641), (936, 639), (939, 672), (923, 690), (917, 724), (895, 719)],
    &[(805, 602), (858, 606), (869, 614), (817, 618)],
    &[(719, 615), (785, 611), (795, 615), (775, 619), (739, 624), (722, 627)],
];

#[rustfmt::skip]
const CHANNEL: Shore = &[
    &[(634, 369), (714, 364), (719, 385), (752, 393), (906, 402), (921, 390), (937, 410),
      (949, 407), (923, 373), (1050, 371), (1050, 591), (842, 591), (716, 529), (712, 499),
      (686, 495), (681, 514), (614, 483), (613, 465), (598, 462), (593, 476), (576, 476),
      (576, 456), (585, 447), (619, 445)],
];

#[rustfmt::skip]
const NILE_BANK: Shore = &[
    &[(467, 385), (545, 385), (557, 395), (498, 402), (474, 397)],
];

#[rustfmt::skip]
const RIVER_BANK: Shore = &[
    &[(858, 311), (944, 307), (944, 319), (858, 335)],
    &[(890, 332), (1050, 326), (1050, 349), (998, 354), (989, 366), (948, 349), (889, 351)],
    &[(992, 357), (1050, 352), (1050, 377), (1013, 370)],
];

fn room(shore: Shore, at: Vec2, margin: f32) -> f32 {
    let mut width = f32::INFINITY;
    for y in [at.y, at.y - margin, at.y + margin] {
        let mut inside = false;
        for path in shore {
            let mut prev = path[path.len() - 1];
            for &(x2, y2) in *path {
                let (x1, y1) = prev;
                if (y1 as f32 > y) != (y2 as f32 > y) {
                    let x = x1 as f32 + (y - y1 as f32) * (x2 - x1) as f32 / (y2 - y1) as f32;
                    inside ^= x > at.x;
                    width = width.min((x - at.x).abs());
                }
                prev = (x2, y2);
            }
        }
        if !inside {
            return 0.0;
        }
    }
    (width - margin * 1.5).max(0.0)
}

struct Wave {
    at: Vec2,
    depth: f32,
    phase: f32,
    width: f32,
    variation: f32,
    light: f32,
}

fn waves(shore: Shore, count: usize, columns: &[f32], spread: f32, margin: f32) -> Vec<Wave> {
    let mut rand = random();
    let mut bounds = egui::Rect::NOTHING;
    for &(x, y) in shore.iter().flat_map(|path| path.iter()) {
        bounds.extend_with(egui::pos2(x as f32, y as f32));
    }
    let mut result = Vec::new();
    for _ in 0..count {
        let depth = rand();
        let at = vec2(
            bounds.left() + bounds.width() * rand(),
            bounds.top() + bounds.height() * depth,
        );
        let limit = room(shore, at, margin);
        if limit < 0.5 {
            continue;
        }
        let distance = columns
            .iter()
            .map(|&c| (c - at.x).abs())
            .fold(f32::INFINITY, f32::min);
        let light = (-(distance / spread).powi(2)).exp();
        let width = (1.7 + rand().powi(2) * 9.0) * (0.6 + depth * 0.65);
        result.push(Wave {
            at,
            depth,
            light,
            width: width.min(limit * 0.6),
            phase: rand() * TAU,
            variation: rand(),
        });
    }
    result
}

static CANAL: LazyLock<Vec<Wave>> =
    LazyLock::new(|| waves(CHANNEL, 2100, &[685.0, 793.0, 853.0, 1018.0], 18.0, 2.7));
static NILE: LazyLock<Vec<Wave>> =
    LazyLock::new(|| waves(NILE_BANK, 132, &[500.0, 516.0], 7.0, 1.4));
static EAST_RIVER: LazyLock<Vec<Wave>> =
    LazyLock::new(|| waves(RIVER_BANK, 550, &[909.0, 1022.0, 946.0], 15.0, 1.9));
static HARBOR: LazyLock<Vec<Wave>> =
    LazyLock::new(|| waves(BASIN, 2620, &[1113.0, 1243.0], 39.0, 4.0));

struct Highlight {
    at: Vec2,
    depth: f32,
    width: f32,
    phase: f32,
    rate: f32,
}

static HIGHLIGHTS: LazyLock<Vec<Highlight>> = LazyLock::new(|| {
    let mut rand = random();
    let mut result = Vec::new();
    for i in 0..236 {
        let depth = rand();
        let (x, y) = if i % 2 == 1 {
            (1101.0 + depth * 20.0, 645.0 + depth * 116.0)
        } else {
            (1240.0 + depth * 10.0, 645.0 + depth * 145.0)
        };
        let at = vec2(
            x + (rand() + rand() + rand() - 1.5) * (29.0 + depth * 49.0),
            y,
        );
        let width = ((3.0 + rand() * 10.0) * (1.0 + 0.6 * depth)).min(room(BASIN, at, 4.0) * 0.5);
        if width > 0.5 {
            result.push(Highlight {
                at,
                depth,
                width,
                phase: rand() * TAU,
                rate: 0.83 + rand() * 0.46,
            });
        }
    }
    result
});
