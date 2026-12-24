//! Formations: a group ordered to a spot with a facing (a right-button drag)
//! lines up in rows square to it, foot soldiers in front, archers behind
//! them, then riders and vehicles, then siege engines and everyone who
//! doesn't fight. The sim places units with [`layout`] and the client draws
//! the same spots while the player drags, so the circles show exactly where
//! the units will stand.
//!
//! Plain float arithmetic only (`sqrt` is exact in IEEE 754), so every
//! machine works out the same spots.

use serde::{Deserialize, Serialize};

/// Where a unit stands in a formation, front to back (`units.roe`'s `rank`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum FormationRank {
    /// Foot soldiers who fight hand to hand: the front line.
    #[default]
    Front,
    /// Foot soldiers who shoot, behind the front line.
    Ranged,
    /// Riders and vehicles (horsemen, tanks), behind the foot.
    Mounted,
    /// Siege engines, and those who don't fight (citizens, caravans), at
    /// the back.
    Rear,
}

impl FormationRank {
    pub const ALL: [FormationRank; 4] = [
        FormationRank::Front,
        FormationRank::Ranged,
        FormationRank::Mounted,
        FormationRank::Rear,
    ];

    /// How far apart two of this rank stand, side by side and row to row,
    /// in tiles: bigger units take more room.
    pub fn spacing(self) -> f32 {
        match self {
            FormationRank::Front | FormationRank::Ranged => 1.0,
            FormationRank::Mounted => 1.4,
            FormationRank::Rear => 1.7,
        }
    }
}

/// One unit to place: where it is now, and its rank.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Member {
    pub position: (f32, f32),
    pub rank: FormationRank,
}

/// How many stand side by side in a row, for a group of `count`: about
/// three times as wide as deep.
pub fn columns(count: usize) -> usize {
    ((count as f32 * 3.0).sqrt().ceil() as usize).clamp(1, count.max(1))
}

/// A facing as a unit vector; `None` if it is too short or not a number.
pub fn unit_facing(facing: (f32, f32)) -> Option<(f32, f32)> {
    let length = (facing.0 * facing.0 + facing.1 * facing.1).sqrt();
    (length.is_finite() && length > 1e-4).then(|| (facing.0 / length, facing.1 / length))
}

/// Where each of `members` stands in a formation centred on `center` and
/// facing `facing` (any length; straight along +x if it has none). Rows run
/// square to the facing, each rank starting a row of its own, the front
/// rank's first row furthest forward and the whole block centred on
/// `center`. Within a rank, those furthest forward now take the front rows,
/// and within a row units keep their order from side to side, so nobody
/// crosses the block to get to their spot. Returns one spot per member, in
/// the same order.
pub fn layout(center: (f32, f32), facing: (f32, f32), members: &[Member]) -> Vec<(f32, f32)> {
    let ahead = unit_facing(facing).unwrap_or((1.0, 0.0));
    // To the right of the facing.
    let side = (ahead.1, -ahead.0);
    let along = |p: (f32, f32), axis: (f32, f32)| p.0 * axis.0 + p.1 * axis.1;
    let width = columns(members.len());

    // Rows front to back: (rank, members' indices), and how far behind the
    // first row each stands.
    let mut rows: Vec<(FormationRank, Vec<usize>)> = Vec::new();
    for rank in FormationRank::ALL {
        let mut of_rank: Vec<usize> = (0..members.len())
            .filter(|&i| members[i].rank == rank)
            .collect();
        // Furthest forward first (ties keep their order).
        of_rank.sort_by(|&a, &b| {
            along(members[b].position, ahead).total_cmp(&along(members[a].position, ahead))
        });
        for row in of_rank.chunks(width) {
            rows.push((rank, row.to_vec()));
        }
    }
    let mut back = Vec::with_capacity(rows.len());
    let mut depth = 0.0;
    for (i, (rank, _)) in rows.iter().enumerate() {
        if i > 0 {
            depth += rank.spacing().max(rows[i - 1].0.spacing());
        }
        back.push(depth);
    }

    let mut spots = vec![center; members.len()];
    for ((rank, mut row), behind) in rows.into_iter().zip(back) {
        // From left to right as they stand.
        row.sort_by(|&a, &b| {
            along(members[a].position, side).total_cmp(&along(members[b].position, side))
        });
        let forward = depth * 0.5 - behind;
        let gap = rank.spacing();
        let middle = (row.len() as f32 - 1.0) * 0.5;
        for (column, index) in row.into_iter().enumerate() {
            let across = (column as f32 - middle) * gap;
            spots[index] = (
                center.0 + ahead.0 * forward + side.0 * across,
                center.1 + ahead.1 * forward + side.1 * across,
            );
        }
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(x: f32, z: f32, rank: FormationRank) -> Member {
        Member {
            position: (x, z),
            rank,
        }
    }

    /// How far forward of the centre a spot is.
    fn forward(spot: (f32, f32), center: (f32, f32), facing: (f32, f32)) -> f32 {
        let f = unit_facing(facing).unwrap();
        (spot.0 - center.0) * f.0 + (spot.1 - center.1) * f.1
    }

    #[test]
    fn foot_soldiers_stand_in_front_and_siege_at_the_back() {
        let center = (10.0, 10.0);
        let facing = (0.0, 3.0);
        let members = [
            member(0.0, 0.0, FormationRank::Rear),
            member(1.0, 0.0, FormationRank::Mounted),
            member(2.0, 0.0, FormationRank::Front),
            member(3.0, 0.0, FormationRank::Ranged),
            member(4.0, 0.0, FormationRank::Front),
        ];
        let spots = layout(center, facing, &members);
        let ahead: Vec<f32> = spots.iter().map(|&s| forward(s, center, facing)).collect();
        // Five units make rows of four: two foot soldiers, then each other
        // rank in a row of its own, front to back.
        assert_eq!(ahead[2], ahead[4]);
        assert!(ahead[2] > ahead[3] && ahead[3] > ahead[1] && ahead[1] > ahead[0]);
        // The block is centred on the target.
        assert!((ahead[2] + ahead[0]).abs() < 1e-5);
    }

    #[test]
    fn a_row_keeps_its_units_order_from_side_to_side() {
        // Facing +x, so the right is -z: the unit furthest to -z now takes
        // the rightmost spot.
        let members = [
            member(0.0, 5.0, FormationRank::Front),
            member(0.0, -5.0, FormationRank::Front),
            member(0.0, 0.0, FormationRank::Front),
        ];
        let spots = layout((20.0, 0.0), (1.0, 0.0), &members);
        assert!(spots[1].1 < spots[2].1 && spots[2].1 < spots[0].1);
        assert!(spots.iter().all(|s| s.0 == 20.0));
        assert_eq!(spots[1].1, -1.0);
    }

    #[test]
    fn a_big_group_makes_rows_wider_than_deep() {
        let members: Vec<Member> = (0..30)
            .map(|i| member(i as f32, 0.0, FormationRank::Front))
            .collect();
        let spots = layout((0.0, 0.0), (0.0, 1.0), &members);
        assert_eq!(columns(30), 10);
        let mut rows: Vec<f32> = spots.iter().map(|s| s.1).collect();
        rows.sort_by(f32::total_cmp);
        rows.dedup();
        assert_eq!(rows, vec![-1.0, 0.0, 1.0]);
        // No two share a spot.
        for (i, a) in spots.iter().enumerate() {
            assert!(spots[i + 1..].iter().all(|b| a != b));
        }
    }

    #[test]
    fn no_facing_faces_along_x() {
        let members = [member(0.0, 0.0, FormationRank::Front)];
        assert_eq!(layout((3.0, 4.0), (0.0, 0.0), &members), vec![(3.0, 4.0)]);
        assert_eq!(unit_facing((f32::NAN, 1.0)), None);
    }
}
