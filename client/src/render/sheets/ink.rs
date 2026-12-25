//! Where on a unit sheet anything is drawn.
//!
//! Most of a cell is empty: it is as large as the widest swing of the arm in
//! it. What the album keeps of a cell, and where on the map a unit may hide
//! another, goes by the part with something on it.

use bevy::math::UVec2;

/// The side of the blocks that a sheet is looked at in, in texels.
pub const BLOCK: usize = 16;

/// Which blocks of a sheet aren't empty: a bit each, a number for a row of
/// them. A sheet is up to 2048 texels across.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Ink {
    rows: Vec<u128>,
}

impl Ink {
    /// Take note of the next [`BLOCK`] rows of texels (or as many as are
    /// left) of a sheet `width` texels across. `empty` is what an empty texel
    /// holds.
    pub fn note(&mut self, texels: &[u8], width: usize, empty: u8) {
        let mut blocks = 0;
        for row in texels.chunks_exact(width) {
            for (block, texels) in row.chunks(BLOCK).enumerate() {
                if !all(texels, empty) {
                    blocks |= 1 << block;
                }
            }
        }
        self.rows.push(blocks);
    }

    /// The part of the texels from `first` to `last` that has something on
    /// it, and a texel around it as far as there is one: what lies beyond is
    /// as empty as that. All of it, if nobody took note.
    pub fn within(&self, first: UVec2, last: UVec2) -> (UVec2, UVec2) {
        if self.rows.is_empty() {
            return (first, last);
        }
        let side = BLOCK as u32;
        let (from, to) = (first / side, last / side);
        let across = (u128::MAX >> (127 - (to.x - from.x))) << from.x;
        let mut blocks = 0;
        let (mut top, mut bottom) = (to.y, from.y);
        for (row, there) in (0..=to.y).zip(&self.rows).skip(from.y as usize) {
            if there & across != 0 {
                blocks |= there & across;
                top = top.min(row);
                bottom = row;
            }
        }
        if blocks == 0 {
            return (first, first);
        }
        let least = UVec2::new(blocks.trailing_zeros(), top) * side;
        let most = UVec2::new(128 - blocks.leading_zeros(), bottom + 1) * side;
        (least.saturating_sub(UVec2::ONE).max(first), most.min(last))
    }
}

/// Whether all of `texels` are `empty`. A page looks at millions of them, so
/// eight at a time.
fn all(texels: &[u8], empty: u8) -> bool {
    let eight = u64::from_ne_bytes([empty; 8]);
    let (words, rest) = texels.as_chunks::<8>();
    words.iter().all(|word| u64::from_ne_bytes(*word) == eight)
        && rest.iter().all(|texel| *texel == empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: u8 = 224;

    /// A sheet with something on it at `spots`.
    fn sheet(size: UVec2, spots: &[(u32, u32)]) -> Vec<u8> {
        let mut texels = vec![EMPTY; (size.x * size.y) as usize];
        for (x, y) in spots {
            texels[(y * size.x + x) as usize] = 7;
        }
        texels
    }

    fn ink(texels: &[u8], size: UVec2) -> Ink {
        let mut ink = Ink::default();
        for rows in texels.chunks(BLOCK * size.x as usize) {
            ink.note(rows, size.x as usize, EMPTY);
        }
        ink
    }

    #[test]
    fn nothing_is_left_out_that_shows_and_little_else_is_kept() {
        let mut seed = 3_u32;
        let mut random = |from: u32, to: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            from + (seed >> 16) % (to - from)
        };
        let mut left_out = 0;
        for _ in 0..300 {
            let size = UVec2::new(random(40, 260), random(40, 260));
            let spots: Vec<_> = (0..random(0, 5))
                .map(|_| (random(0, size.x), random(0, size.y)))
                .collect();
            let texels = sheet(size, &spots);
            let ink = ink(&texels, size);
            let a = UVec2::new(random(0, size.x), random(0, size.y));
            let b = UVec2::new(random(0, size.x), random(0, size.y));
            let (first, last) = (a.min(b), a.max(b));
            let (least, most) = ink.within(first, last);
            assert!(least.cmpge(first).all() && most.cmple(last).all());
            assert!(least.cmple(most).all());
            // A texel beyond what is kept shows as the nearest one that is.
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    let kept = UVec2::new(x, y).clamp(least, most);
                    let at = |texel: UVec2| texels[(texel.y * size.x + texel.x) as usize];
                    assert_eq!(at(kept), at(UVec2::new(x, y)), "{x} {y} of {size}");
                }
            }
            // It goes by blocks: a spot just outside may be in one of them.
            let side = BLOCK as u32;
            let (from, to) = (first / side, last / side);
            let near: Vec<UVec2> = spots
                .iter()
                .map(|&(x, y)| UVec2::new(x, y))
                .filter(|&spot| (spot / side).cmpge(from).all() && (spot / side).cmple(to).all())
                .collect();
            match near.iter().copied().reduce(UVec2::min) {
                None => assert_eq!((least, most), (first, first)),
                Some(corner) => {
                    let other = near.iter().copied().reduce(UVec2::max).unwrap();
                    assert!((least + side + 1).cmpge(corner).all());
                    assert!(most.cmple(other + side + 1).all());
                }
            }
            left_out += usize::from((least, most) != (first, last));
        }
        assert!(left_out > 200, "{left_out}");
    }

    #[test]
    fn the_widest_sheet_is_looked_at_to_its_edge() {
        let size = UVec2::new(2048, 40);
        let ink = ink(&sheet(size, &[(2047, 39), (3, 0)]), size);
        let (first, last) = (UVec2::ZERO, size - 1);
        assert_eq!(ink.within(first, last), (first, last));
        let right = UVec2::new(1024, 0);
        assert_eq!(ink.within(right, last), (UVec2::new(2031, 31), last));
        // Without a look at it, all of it counts.
        assert_eq!(Ink::default().within(right, last), (right, last));
    }
}
