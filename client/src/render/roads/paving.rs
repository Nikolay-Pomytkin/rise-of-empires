//! City streets, painted once at startup.
//!
//! Each era is one sRGB texture repeating every six world tiles (the parent's
//! `TEXTURE_TILES`), u along grid x and v along grid z. Stones meet on a
//! bevel and a fine seam in the height. The parent's [`super::lit_texels`]
//! lights that from screen-up, grid +x and +z. Alpha stays near a half: a
//! little scuff noise, not enough to shove a soft edge. Modern bitumen
//! uses the same repeat, with subdued grain beneath the road markings.

/// World tiles across the bitmap, on both axes. An integer count of courses
/// and stones over these six tiles is what makes the bond seamless.
const TILES: f32 = super::TEXTURE_TILES;

/// Herringbone cells across the six tiles. A 2:1 paver is two cells by one,
/// and the bond repeats every four, so the count has to divide by four.
/// 48 cells is a paver of 0.25 by 0.125 tiles, the tiling of the 0.26 by 0.13
/// size that still closes on the texture.
const PAVER_CELLS: i32 = 48;
const CELL: f32 = TILES / PAVER_CELLS as f32;

/// One stone under a texel: which stone, where in it, and how far the joint is.
#[derive(Clone, Copy, Debug)]
struct Face {
    col: i32,
    row: i32,
    /// Position across the stone, 0 at one joint and 1 at the other.
    fu: f32,
    fv: f32,
    /// Distance to the nearest joint, in tiles.
    joint: f32,
    /// This stone's width along `fu` and `fv`, in tiles.
    span_u: f32,
    span_v: f32,
    /// The long side (`fu`, the paver's length) runs along grid x.
    #[cfg(test)]
    along_x: bool,
}

/// A running bond over the six-tile repeat. Counts are exact, so course 0 and
/// the course past the far edge are the same course.
#[derive(Clone, Copy)]
struct Bond {
    stones: i32,
    courses: i32,
    /// How far a whole course slides off a true half-bond, in stones.
    slip: f32,
    /// How far one joint wanders from its course's rhythm, in stones.
    jig: f32,
    /// How far a course boundary wanders, in courses.
    wave: f32,
    /// Share of stones cracked through into two.
    split: f32,
    seed: u32,
}

/// Large weathered flags: three courses and two stones a tile. The wander is
/// small next to a cut stone, enough that the courses are not a ruled grid.
const FLAGS: Bond = Bond {
    stones: 12,
    courses: 18,
    slip: 0.08,
    jig: 0.12,
    wave: 0.10,
    split: 0.0,
    seed: 11,
};

/// Setts: four courses and three stones a tile, slipped off the half-bond
/// and a little crooked, so the joints never make a straight ladder.
const SETTS: Bond = Bond {
    stones: 18,
    courses: 24,
    slip: 0.22,
    jig: 0.28,
    wave: 0.20,
    split: 0.14,
    seed: 29,
};

/// Joint geometry and corrections for the average brightness after lighting.
#[derive(Clone, Copy)]
struct Profile {
    bevel: f32,
    seam: f32,
    rise: f32,
    dip: f32,
    dish: f32,
    relief: f32,
    lift: [f32; 3],
}

/// At 256 texels the bevel spans several samples.
const FLAG: Profile = Profile {
    bevel: 0.078,
    seam: 0.022,
    rise: 0.15,
    dip: 0.028,
    dish: 0.045,
    relief: 0.38,
    lift: [0.9836, 0.9846, 0.9867],
};
const SETT: Profile = Profile {
    bevel: 0.050,
    seam: 0.015,
    rise: 0.14,
    dip: 0.024,
    dish: 0.035,
    relief: 0.36,
    lift: [0.9875, 0.9865, 0.9879],
};
const PAVER: Profile = Profile {
    bevel: 0.026,
    seam: 0.008,
    rise: 0.22,
    dip: 0.04,
    dish: 0.04,
    relief: 0.50,
    lift: [1.0, 1.0, 1.0],
};

/// sRGB RGBA, `size` texels square (`size * size * 4` bytes).
pub(super) fn texels(size: usize, era: u8) -> Vec<u8> {
    match era {
        1 => street(size, FLAGS, FLAG, 0.20, 81, sandstone),
        2 => street(size, SETTS, SETT, 0.10, 91, sett),
        3 => pavers(size),
        _ => asphalt(size),
    }
}

/// Sunlit charcoal bitumen. Keep contrast mostly in broad patches of
/// binder so individual chips never flash white as the camera moves.
fn asphalt(size: usize) -> Vec<u8> {
    let mut texels = Vec::with_capacity(size * size * 4);
    for v in 0..size {
        for u in 0..size {
            let x = (u as f32 + 0.5) / size as f32;
            let z = (v as f32 + 0.5) / size as f32;
            let noise = |cells: i32, seed| {
                super::wrapped_noise(x * cells as f32, z * cells as f32, cells, seed) - 0.5
            };
            let binder = noise(3, 311);
            let patch = noise(8, 312);
            let aggregate = noise(43, 313);
            let dust = noise(19, 314);
            let grain = super::hash01(u as i32, v as i32, 315) - 0.5;
            // Short sealed cracks disappear into the surrounding material.
            let line = 1.0 - super::smoothstep((noise(6, 316).abs() - 0.018) / 0.052);
            let crack = line * super::smoothstep((patch - 0.08) / 0.24);
            let tone = 7.0 * binder + 5.0 * patch + 7.0 * aggregate + 5.0 * dust + 4.0 * grain
                - 6.0 * crack;
            let rgb = [84.0 + 3.0 * binder, 87.0, 88.0 - 2.0 * binder];
            texels.extend(rgb.map(|c| (c + tone).round() as u8));
            texels.push((128.0 + 32.0 * patch).round() as u8);
        }
    }
    texels
}

fn street(
    size: usize,
    bond: Bond,
    profile: Profile,
    chips: f32,
    seed: u32,
    colour: fn(&Face, f32, f32, f32, usize) -> [f32; 3],
) -> Vec<u8> {
    surface(
        size,
        bond.stones,
        bond.courses,
        profile,
        chips,
        seed,
        move |x, z| laid(bond, x, z),
        colour,
    )
}

fn pavers(size: usize) -> Vec<u8> {
    surface(
        size,
        PAVER_CELLS,
        PAVER_CELLS,
        PAVER,
        0.06,
        101,
        paver,
        clay,
    )
}

fn surface(
    size: usize,
    nx: i32,
    nz: i32,
    profile: Profile,
    chips: f32,
    seed: u32,
    face_at: impl Fn(f32, f32) -> Face,
    colour: impl Fn(&Face, f32, f32, f32, usize) -> [f32; 3],
) -> Vec<u8> {
    let n = size * size;
    let mut height = vec![0.0; n];
    let mut albedo = vec![[0.0; 3]; n];
    let mut hollow = vec![1.0; n];
    let mut edge = vec![0.5; n];
    for v in 0..size {
        for u in 0..size {
            let (tu, tv) = (u as f32 + 0.5, v as f32 + 0.5);
            let x = tu / size as f32 * TILES;
            let z = tv / size as f32 * TILES;
            let face = face_at(x, z);
            let joint = chipped(&face, nx, nz, chips, seed);
            let (h, shade) = carve(joint, sit(face.col, face.row, nx, nz, seed), profile);
            let mut rgb = colour(&face, joint, tu, tv, size);
            for (channel, lift) in rgb.iter_mut().zip(profile.lift) {
                *channel = (*channel * lift).clamp(0.0, 1.0);
            }
            let i = v * size + u;
            height[i] = h;
            albedo[i] = rgb;
            hollow[i] = shade;
            // The parent's edge noise, pulled in so a scuff barely leaves a half.
            let n = super::edge_noise(tu, tv, size, seed);
            edge[i] = 0.5 + (n - 0.5) * 0.16;
        }
    }
    super::lit_texels(size, &height, &albedo, &hollow, profile.relief, &edge)
}

fn carve(joint: f32, sit: f32, profile: Profile) -> (f32, f32) {
    let up = super::smoothstep(joint / profile.bevel);
    // Narrower than the bevel: a groove in the joint, not a band of mortar.
    let groove = 1.0 - super::smoothstep(joint / profile.seam);
    let worn = super::smoothstep((joint - profile.bevel) / profile.bevel);
    let dish = 1.0 - profile.dish * worn;
    let height = up * dish * sit * profile.rise - groove * profile.dip;
    // A touch of contact shadow. The seam itself is the lit groove, not pigment.
    let hollow = 1.0 - 0.03 * groove;
    (height, hollow)
}

fn sit(col: i32, row: i32, nx: i32, nz: i32, seed: u32) -> f32 {
    0.9 + 0.2 * super::hash01(col.rem_euclid(nx), row.rem_euclid(nz), seed.wrapping_add(8))
}

fn chipped(face: &Face, nx: i32, nz: i32, chance: f32, seed: u32) -> f32 {
    let c = face.col.rem_euclid(nx);
    let r = face.row.rem_euclid(nz);
    if super::hash01(c, r, seed.wrapping_add(3)) >= chance {
        return face.joint;
    }
    let u = if super::hash01(c, r, seed.wrapping_add(4)) < 0.5 {
        face.fu
    } else {
        1.0 - face.fu
    };
    let v = if super::hash01(c, r, seed.wrapping_add(5)) < 0.5 {
        face.fv
    } else {
        1.0 - face.fv
    };
    let reach = face.span_u.min(face.span_v) * 0.34;
    let d = ((u * face.span_u).powi(2) + (v * face.span_v).powi(2)).sqrt();
    if d < reach {
        face.joint.min(d * 0.55)
    } else {
        face.joint
    }
}

/// Corner rounded, so the bevel turns the corner instead of meeting in a point.
fn gap(du: f32, dv: f32) -> f32 {
    let k = 0.009;
    let h = (0.5 + 0.5 * (dv - du) / k).clamp(0.0, 1.0);
    (dv + (du - dv) * h - k * h * (1.0 - h)).max(0.0)
}

fn course_edge(bond: Bond, boundary: i32, x: f32) -> f32 {
    let b = boundary.rem_euclid(bond.courses);
    let slip = (super::hash01(b, 1, bond.seed) - 0.5) * bond.wave;
    // Integer cycles across the repeat, reduced before the sine so a negative
    // x and the same x one repeat over agree.
    let turns = (2.0 * x / TILES).rem_euclid(1.0);
    let phase = super::hash01(b, 2, bond.seed);
    let wobble = (std::f32::consts::TAU * (turns + phase)).sin() * bond.wave * 0.5;
    boundary as f32 + slip + wobble
}

fn along_edge(bond: Bond, boundary: i32, row: i32) -> f32 {
    let r = row.rem_euclid(bond.courses);
    let b = boundary.rem_euclid(bond.stones);
    let stag = if r % 2 == 1 { 0.5 } else { 0.0 };
    let slip = (super::hash01(r, 3, bond.seed) - 0.5) * bond.slip;
    let jig = (super::hash01(b, r, bond.seed.wrapping_add(4)) - 0.5) * bond.jig;
    boundary as f32 + stag + slip + jig
}

fn laid(bond: Bond, x: f32, z: f32) -> Face {
    let rz = z * bond.courses as f32 / TILES;
    let ax = x * bond.stones as f32 / TILES;
    let rz0 = rz.floor() as i32;
    let mut row = rz0;
    let mut fv = rz - rz0 as f32;
    let mut row_span = 1.0;
    for i in (rz0 - 2)..=(rz0 + 2) {
        let lo = course_edge(bond, i, x);
        let hi = course_edge(bond, i + 1, x);
        if rz >= lo && rz < hi && hi > lo {
            row = i;
            row_span = hi - lo;
            fv = (rz - lo) / row_span;
            break;
        }
    }
    let ax0 = ax.floor() as i32;
    let mut col = ax0;
    let mut fu = ax - ax0 as f32;
    let mut span = 1.0;
    for i in (ax0 - 2)..=(ax0 + 2) {
        let lo = along_edge(bond, i, row);
        let hi = along_edge(bond, i + 1, row);
        if ax >= lo && ax < hi && hi > lo {
            col = i;
            span = hi - lo;
            fu = (ax - lo) / span;
            break;
        }
    }
    let span_u = span * TILES / bond.stones as f32;
    let span_v = row_span * TILES / bond.courses as f32;
    let mut du = fu.min(1.0 - fu) * span_u;
    if bond.split > 0.0 {
        let c = col.rem_euclid(bond.stones);
        let r = row.rem_euclid(bond.courses);
        if super::hash01(c, r, bond.seed.wrapping_add(9)) < bond.split {
            let at = 0.32 + 0.36 * super::hash01(c, r, bond.seed.wrapping_add(10));
            du = du.min((fu - at).abs() * span_u);
        }
    }
    let dv = fv.min(1.0 - fv) * span_v;
    Face {
        col,
        row,
        fu,
        fv,
        joint: gap(du, dv),
        span_u,
        span_v,
        #[cfg(test)]
        along_x: true,
    }
}

fn paver(x: f32, z: f32) -> Face {
    let sx = x / CELL;
    let sz = z / CELL;
    let ix = sx.floor() as i32;
    let iz = sz.floor() as i32;
    let fx = sx - ix as f32;
    let fz = sz - iz as f32;
    // (column - row) mod 4: 0 and 1 are one horizontal paver, 2 and 3 one vertical.
    let key = (ix - iz).rem_euclid(4);
    let (col, row, fu, fv) = if key < 2 {
        (ix - key, iz, (key as f32 + fx) * 0.5, fz)
    } else {
        let from = 3 - key;
        (ix, iz - from, (from as f32 + fz) * 0.5, fx)
    };
    let span_u = CELL * 2.0;
    let span_v = CELL;
    let du = fu.min(1.0 - fu) * span_u;
    let dv = fv.min(1.0 - fv) * span_v;
    Face {
        col,
        row,
        fu,
        fv,
        joint: gap(du, dv),
        span_u,
        span_v,
        #[cfg(test)]
        along_x: key < 2,
    }
}

fn tone(col: i32, row: i32, seed: u32, spread: f32) -> f32 {
    1.0 + spread * (super::hash01(col, row, seed) - 0.5)
}

fn age(u: f32, v: f32, size: usize, seed: u32, spread: f32) -> f32 {
    // Broad patches, two octaves. Nothing at the scale of a texel.
    1.0 + spread * (super::fractal(u, v, size, 3, 2, seed) - 0.5)
}

fn polish(joint: f32) -> f32 {
    1.0 + 0.03 * super::smoothstep(joint / 0.04)
}

fn sandstone(face: &Face, joint: f32, u: f32, v: f32, size: usize) -> [f32; 3] {
    let c = face.col.rem_euclid(FLAGS.stones);
    let r = face.row.rem_euclid(FLAGS.courses);
    let cloud = super::fractal(u, v, size, 3, 2, 17) - 0.5;
    // Warm where the cloud is high, paler where it is low. The mean stays put.
    let mut rgb = [175.0 / 255.0, 146.0 / 255.0, 111.0 / 255.0];
    rgb[0] *= 1.0 + 0.05 * cloud;
    rgb[1] *= 1.0 + 0.015 * cloud;
    rgb[2] *= 1.0 - 0.06 * cloud;
    let scale = tone(c, r, 19, 0.16) * (1.0 + 0.07 * cloud) * polish(joint);
    rgb.map(|channel| channel * scale)
}

fn sett(face: &Face, joint: f32, u: f32, v: f32, size: usize) -> [f32; 3] {
    let c = face.col.rem_euclid(SETTS.stones);
    let r = face.row.rem_euclid(SETTS.courses);
    let kind = super::hash01(c, r, 41);
    // A few replacements. The warm one is sandstone, the cool one grey, and
    // they pull the mean in opposite directions.
    // Close to the grey-beige, so a replacement reads as another stone.
    let rgb = if kind < 0.035 {
        [172.0 / 255.0, 154.0 / 255.0, 122.0 / 255.0]
    } else if kind > 0.965 {
        [154.0 / 255.0, 152.0 / 255.0, 142.0 / 255.0]
    } else {
        [162.0 / 255.0, 149.0 / 255.0, 129.0 / 255.0]
    };
    let scale = tone(c, r, 43, 0.11) * age(u, v, size, 45, 0.05) * polish(joint);
    rgb.map(|channel| channel * scale)
}

/// Three clays around the russet mean, close enough that a kiln batch is a
/// shift of tone and not a different brick.
const CLAYS: [[f32; 3]; 3] = [
    [158.0 / 255.0, 107.0 / 255.0, 84.0 / 255.0],
    [151.0 / 255.0, 101.0 / 255.0, 79.0 / 255.0],
    [144.0 / 255.0, 95.0 / 255.0, 74.0 / 255.0],
];

fn kiln(col: i32, row: i32) -> usize {
    let c = col.rem_euclid(PAVER_CELLS);
    let r = row.rem_euclid(PAVER_CELLS);
    let batch = super::hash01(c / 6, r / 6, 70);
    let mut which = if batch < 0.34 {
        0
    } else if batch < 0.67 {
        1
    } else {
        2
    };
    if super::hash01(c, r, 71) > 0.88 {
        which = (super::hash01(c, r, 72) * 2.999) as i32;
    }
    which.clamp(0, 2) as usize
}

fn clay(face: &Face, joint: f32, u: f32, v: f32, size: usize) -> [f32; 3] {
    let c = face.col.rem_euclid(PAVER_CELLS);
    let r = face.row.rem_euclid(PAVER_CELLS);
    let dust = 0.99 + 0.02 * super::fractal(u, v, size, 6, 2, 74);
    let scale = tone(c, r, 76, 0.06) * dust * polish(joint);
    CLAYS[kiln(face.col, face.row)].map(|channel| channel * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_era_is_square_rgba() {
        for era in 1..=4 {
            for size in [1_usize, 15, 48] {
                assert_eq!(
                    texels(size, era).len(),
                    size * size * 4,
                    "era {era} size {size}"
                );
            }
        }
    }

    #[test]
    fn modern_asphalt_keeps_the_aggregate_subtle() {
        let tex = texels(256, 4);
        let mean = mean_rgb(&tex);
        for (c, target) in [84.0, 87.0, 88.0].into_iter().enumerate() {
            assert!((mean[c] - target).abs() < 2.0, "{mean:?}");
            let mut variance = 0.0;
            for px in tex.chunks_exact(4) {
                let diff = f32::from(px[c]) - mean[c];
                assert!(diff.abs() < 16.0, "channel {c} outlier {px:?}");
                variance += diff * diff;
            }
            let deviation = (variance / (256.0 * 256.0)).sqrt();
            assert!((1.5..4.5).contains(&deviation), "{deviation}");
        }
    }

    #[test]
    fn negative_coordinates_wrap_to_the_far_side() {
        let points = [
            (0.0, 0.0),
            (0.01, 0.01),
            (-0.001, 0.2),
            (-0.001, -0.001),
            (-0.2, 1.3),
            (-1.7, -2.4),
            (5.99, 0.05),
            (6.0, 6.0),
            (-6.01, 3.2),
            (12.4, -7.8),
        ];
        for (x, z) in points {
            assert_wrap(FLAGS, x, z);
            assert_wrap(SETTS, x, z);
            assert_paver_wrap(x, z);
        }
    }

    #[test]
    fn staggered_courses_and_the_running_bond_fill_the_repeat() {
        // Three courses and two stones a tile, four and three for the setts.
        assert_eq!((FLAGS.courses, FLAGS.stones), (18, 12));
        assert_eq!((SETTS.courses, SETTS.stones), (24, 18));
        for bond in [FLAGS, SETTS] {
            for x in [0.2_f32, 1.7, 4.4] {
                assert_eq!(distinct(bond, x, true), bond.courses as usize, "{x}");
            }
            for z in [0.3_f32, 2.2, 5.1] {
                assert_eq!(distinct(bond, z, false), bond.stones as usize, "{z}");
            }
        }
    }

    #[test]
    fn herringbone_pavers_are_two_to_one_over_forty_eight_cells() {
        assert_eq!(PAVER_CELLS, 48);
        assert_eq!(PAVER_CELLS % 4, 0);
        let p = paver(0.04, 0.04);
        assert!(p.along_x);
        assert!((p.span_u - 2.0 * CELL).abs() < 1e-5);
        assert!((p.span_v - CELL).abs() < 1e-5);
        assert!((p.span_u / p.span_v - 2.0).abs() < 1e-5);
        let mut saw_x = false;
        let mut saw_z = false;
        for i in 0..4 {
            let q = paver((i as f32 + 0.5) * CELL, 0.5 * CELL);
            assert!((0.0..1.0).contains(&q.fu), "{}", q.fu);
            assert!((0.0..1.0).contains(&q.fv), "{}", q.fv);
            if q.along_x {
                saw_x = true;
            } else {
                saw_z = true;
            }
        }
        assert!(
            saw_x && saw_z,
            "a run of four cells holds both orientations"
        );
    }

    #[test]
    fn lit_paving_retains_its_palette() {
        let want = [
            (1_u8, [175.0, 146.0, 111.0]),
            (2, [162.0, 149.0, 129.0]),
            (3, [151.0, 101.0, 79.0]),
        ];
        for (era, rgb) in want {
            let tex = texels(256, era);
            assert_eq!(tex.len(), 256 * 256 * 4);
            let mean = mean_rgb(&tex);
            for c in 0..3 {
                assert!(
                    (mean[c] - rgb[c]).abs() <= 8.0,
                    "era {era} channel {c}: {mean:?} against {rgb:?}"
                );
            }
        }
    }

    #[test]
    fn scuffs_sit_near_half_alpha_and_joints_are_not_inked() {
        for era in 1..=3 {
            let tex = texels(256, era);
            let mut alpha = 0.0_f32;
            let mut lo = 255_u8;
            let mut hi = 0_u8;
            let mut darkest = 255_u8;
            let n = (256 * 256) as f32;
            for px in tex.chunks(4) {
                alpha += f32::from(px[3]) / n;
                lo = lo.min(px[3]);
                hi = hi.max(px[3]);
                darkest = darkest.min(px[0].min(px[1]).min(px[2]));
            }
            assert!((118.0..138.0).contains(&alpha), "era {era} alpha {alpha}");
            assert!(lo >= 96 && hi <= 160, "era {era} alpha {lo}..{hi}");
            assert!(darkest > 18, "era {era} darkest {darkest}");
        }
    }

    #[test]
    fn the_bitmap_repeats_on_both_axes() {
        // Compare with the strongest internal step because a course joint
        // can fall directly on the repeat in the first three eras.
        for era in 1..=4 {
            for size in [64_usize, 256] {
                let tex = texels(size, era);
                for horizontal in [true, false] {
                    let steps: Vec<f32> = (0..size)
                        .map(|i| edge_step(&tex, size, i, (i + 1) % size, horizontal))
                        .collect();
                    let seam = steps[size - 1];
                    let worst = steps[..size - 1].iter().copied().fold(0.0_f32, f32::max);
                    assert!(
                        seam <= worst * 1.35 + 2.0,
                        "era {era} size {size} horizontal {horizontal}: seam {seam} against {worst}"
                    );
                }
            }
        }
    }

    fn assert_wrap(bond: Bond, x: f32, z: f32) {
        let origin = laid(bond, x, z);
        assert!(on_stone(&origin), "{origin:?}");
        for (dx, dz) in [(TILES, 0.0), (0.0, TILES), (-TILES, -TILES), (TILES, TILES)] {
            let shifted = laid(bond, x + dx, z + dz);
            assert!(
                same_face(origin, shifted, bond.stones, bond.courses),
                "({x}, {z}) + ({dx}, {dz}): {origin:?} vs {shifted:?}"
            );
        }
    }

    fn assert_paver_wrap(x: f32, z: f32) {
        let origin = paver(x, z);
        assert!(on_stone(&origin), "{origin:?}");
        for (dx, dz) in [(TILES, 0.0), (0.0, TILES), (-TILES, -TILES)] {
            let shifted = paver(x + dx, z + dz);
            assert!(
                same_face(origin, shifted, PAVER_CELLS, PAVER_CELLS),
                "paver ({x}, {z}) + ({dx}, {dz}): {origin:?} vs {shifted:?}"
            );
        }
    }

    fn on_stone(face: &Face) -> bool {
        (-1e-3..1.0 + 1e-3).contains(&face.fu)
            && (-1e-3..1.0 + 1e-3).contains(&face.fv)
            && face.joint >= -1e-4
            && face.span_u > 0.05
            && face.span_v > 0.05
    }

    fn same_face(a: Face, b: Face, nx: i32, nz: i32) -> bool {
        const CLOSE: f32 = 2e-3;
        a.col.rem_euclid(nx) == b.col.rem_euclid(nx)
            && a.row.rem_euclid(nz) == b.row.rem_euclid(nz)
            && a.along_x == b.along_x
            && (a.fu - b.fu).abs() < CLOSE
            && (a.fv - b.fv).abs() < CLOSE
            && (a.joint - b.joint).abs() < CLOSE
            && (a.span_u - b.span_u).abs() < CLOSE
            && (a.span_v - b.span_v).abs() < CLOSE
    }

    /// Courses along a vertical line, or stones along a horizontal one.
    fn distinct(bond: Bond, at: f32, rows: bool) -> usize {
        let mut seen = [false; 32];
        for i in 0..900 {
            let t = (i as f32 + 0.5) / 900.0 * TILES;
            let face = if rows {
                laid(bond, at, t)
            } else {
                laid(bond, t, at)
            };
            assert!(on_stone(&face), "{face:?}");
            let id = if rows {
                face.row.rem_euclid(bond.courses)
            } else {
                face.col.rem_euclid(bond.stones)
            };
            seen[id as usize] = true;
        }
        let n = if rows { bond.courses } else { bond.stones };
        seen.iter().take(n as usize).filter(|hit| **hit).count()
    }

    fn mean_rgb(tex: &[u8]) -> [f32; 3] {
        let mut mean = [0.0_f32; 3];
        let n = (tex.len() / 4) as f32;
        for px in tex.chunks(4) {
            for c in 0..3 {
                mean[c] += f32::from(px[c]) / n;
            }
        }
        mean
    }

    fn pixel(tex: &[u8], size: usize, u: usize, v: usize) -> [f32; 3] {
        let i = (v * size + u) * 4;
        [tex[i], tex[i + 1], tex[i + 2]].map(f32::from)
    }

    fn edge_step(tex: &[u8], size: usize, a: usize, b: usize, horizontal: bool) -> f32 {
        (0..size)
            .map(|i| {
                let (p, q) = if horizontal {
                    (pixel(tex, size, a, i), pixel(tex, size, b, i))
                } else {
                    (pixel(tex, size, i, a), pixel(tex, size, i, b))
                };
                (0..3).map(|c| (p[c] - q[c]).abs()).sum::<f32>()
            })
            .sum::<f32>()
            / size as f32
    }
}
