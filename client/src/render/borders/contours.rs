//! A single graph of edges between tiles with different owners. A disputed
//! edge occurs once, with a team on each side. Neutral ground includes the
//! area outside the map, so even a border along the map edge closes.
use crate::fog::inside_territory;
use bevy::prelude::Vec2;
use shared::{PlayerId, Territory};
use std::collections::BTreeMap;

pub struct Contour {
    pub left: PlayerId,
    pub right: PlayerId,
    pub points: Vec<Vec2>,
}

// Integer coordinates of the tile immediately southwest of a corner.
type Corner = (i32, i32);

fn point((x, z): Corner) -> Vec2 {
    Vec2::new(x as f32 + 0.5, z as f32 + 0.5)
}

struct Edge {
    from: Corner,
    to: Corner,
    left: PlayerId,
    right: PlayerId,
}

impl Edge {
    // Interpolate between the two tile centres with the same distances
    // used by fog. This preserves circular arcs and straight bisectors.
    fn crossing(&self, land: &Territory) -> Vec2 {
        let (a, b) = (point(self.from), point(self.to));
        let mid = a.midpoint(b);
        if mid.abs().max_element() > land.half() as f32 {
            return mid;
        }
        let toward = (b - a).perp() * 0.5;
        let inside = inside_territory(land.claims(), self.left, mid + toward).max(0.);
        let outside = (-inside_territory(land.claims(), self.left, mid - toward)).max(0.);
        mid + toward * ((outside - inside) / (outside + inside).max(1e-5))
    }
}

#[derive(Default)]
struct Graph {
    edges: Vec<Edge>,
    incident: BTreeMap<Corner, Vec<usize>>,
}

impl Graph {
    fn add(&mut self, from: Corner, to: Corner, left: PlayerId, right: PlayerId) {
        if left == right {
            return;
        }
        // Orient each pair consistently, with neutral always on the right.
        let (from, to, left, right) = if left > right {
            (from, to, left, right)
        } else {
            (to, from, right, left)
        };
        self.incident
            .entry(from)
            .or_default()
            .push(self.edges.len());
        self.incident.entry(to).or_default().push(self.edges.len());
        self.edges.push(Edge {
            from,
            to,
            left,
            right,
        });
    }

    // When two pieces of land only touch diagonally, round the corner
    // of each separately. Joining all four edges would draw a false X.
    fn diagonal(&self, corner: Corner) -> bool {
        let edges = &self.incident[&corner];
        edges.len() == 4 && edges.iter().all(|&i| self.edges[i].right.is_neutral())
    }

    fn trace(&self, land: &Territory, start: usize, seen: &mut [bool]) -> Contour {
        let first = &self.edges[start];
        let mut corners = Vec::new();
        let mut crossings = Vec::new();
        let mut splits = Vec::new();
        let mut i = start;
        loop {
            seen[i] = true;
            let edge = &self.edges[i];
            if self.diagonal(edge.from) {
                splits.push(corners.len());
            }
            corners.push(point(edge.from));
            crossings.push(edge.crossing(land));
            // Three or four regions meet here. Every branch must stop at
            // exactly this same point, including after smoothing.
            let incident = &self.incident[&edge.to];
            if let [a, b] = incident[..] {
                i = if i == a { b } else { a };
            } else if self.diagonal(edge.to) {
                // Land is on the left, so turn left around this tile.
                let turn = (point(edge.to) - point(edge.from)).perp();
                i = *incident
                    .iter()
                    .find(|&&j| point(self.edges[j].to) == point(edge.to) + turn)
                    .unwrap();
            } else {
                corners.push(point(edge.to));
                break;
            }
            if i == start {
                break;
            }
            debug_assert!(!seen[i] && self.edges[i].from == edge.to);
        }
        Contour {
            left: first.left,
            right: first.right,
            points: smooth(&corners, &crossings, &splits),
        }
    }
}

pub(super) fn contours(territory: &Territory) -> Vec<Contour> {
    let mut graph = Graph::default();
    let half = territory.half();
    let owner = |x, z| territory.owner(x, z).unwrap_or(PlayerId::NEUTRAL);
    for z in -half..=half + 1 {
        for x in -half..=half + 1 {
            let here = owner(x, z);
            graph.add((x - 1, z - 1), (x, z - 1), here, owner(x, z - 1));
            graph.add((x - 1, z - 1), (x - 1, z), owner(x - 1, z), here);
        }
    }
    let mut paths = Vec::new();
    let mut seen = vec![false; graph.edges.len()];
    // Trace junction to junction first. Anything remaining is a closed loop.
    for (i, edge) in graph.edges.iter().enumerate() {
        if graph.incident[&edge.from].len() != 2 && !graph.diagonal(edge.from) {
            paths.push(graph.trace(territory, i, &mut seen));
        }
    }
    for i in 0..seen.len() {
        if !seen[i] {
            paths.push(graph.trace(territory, i, &mut seen));
        }
    }
    paths
}

/// Each grid corner sits in a square bounded by the four surrounding tile
/// centres. Keep its control point strictly inside that square. Connect
/// neighbouring controls across their common side and round the bend within
/// each square. Every tile stays on the right side, even on a one-tile neck.
fn smooth(corners: &[Vec2], crossings: &[Vec2], splits: &[usize]) -> Vec<Vec2> {
    let n = corners.len();
    let open = n > crossings.len();
    let interior = if open { 1..n - 1 } else { 0..n };
    let mut controls = corners.to_vec();
    for i in interior.clone() {
        controls[i] = crossings[(i + n - 1) % n].midpoint(crossings[i]);
    }
    // Weight by the distance to each neighbour to avoid kinks where a
    // smooth arc passes very close to a tile centre.
    // Leave 0.04 tiles of clearance on each side of a tile centre.
    let margin = Vec2::splat(0.46);
    let mut next = controls.clone();
    for _ in 0..4 {
        for i in interior.clone() {
            let a = controls[(i + n - 1) % n];
            let b = controls[(i + 1) % n];
            let da = a.distance(controls[i]);
            let db = b.distance(controls[i]);
            let avg = a.lerp(b, da / (da + db).max(1e-5));
            let p = controls[i].midpoint(avg);
            next[i] = p.clamp(corners[i] - margin, corners[i] + margin);
        }
        for &i in splits {
            // Opposite quadrants stay on opposite sides of the diagonal.
            let turn = corners[(i + 1) % n] - corners[i];
            next[i] = corners[i] + 0.25 * (turn + turn.perp());
        }
        std::mem::swap(&mut controls, &mut next);
    }

    // Two cubic arcs share both a point and a tangent on their common
    // side. At a junction the endpoint stays exactly at the grid corner.
    let join = |i: usize| {
        let j = (i + 1) % n;
        let step = corners[j] - corners[i];
        let (a, b) = (controls[i], controls[j]);
        let t = (0.5 - (a - corners[i]).dot(step)) / (b - a).dot(step);
        a.lerp(b, t)
    };
    let mut knots = Vec::with_capacity(n + 1);
    knots.push(if open { controls[0] } else { join(n - 1) });
    for i in 0..n {
        knots.push(if open && i + 1 == n {
            controls[i]
        } else {
            join(i)
        });
    }
    // Aim along the neighbouring crossings, with shorter handles on tight
    // turns. Clip both handles along their common tangent to stay in the cell.
    let tangent = |i: usize| {
        if open && (i == 0 || i == n) {
            return Vec2::ZERO;
        }
        let a = knots[i] - knots[(i + n - 1) % n];
        let b = knots[i % n + 1] - knots[i];
        (a.normalize_or_zero() + b.normalize_or_zero()) / 6.
    };
    let handle = |p: Vec2, delta: Vec2, centre: Vec2| {
        let room = Vec2::splat(0.5) - delta.signum() * (p - centre);
        let t = (room / delta.abs().max(Vec2::splat(1e-6)))
            .min_element()
            .clamp(0., 1.);
        p + delta * t
    };
    let mut curve = Vec::with_capacity(knots.len());
    curve.push(knots[0]);
    for (i, pair) in knots.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let chord = to - from;
        let len = chord.length();
        let (a, b) = if splits.binary_search(&i).is_ok() {
            // Two curves share this cell. Keep each in its own triangular
            // half even when one of the neighbouring tiles is barely owned.
            (controls[i], controls[i])
        } else {
            (
                handle(from, tangent(i) * len, corners[i]),
                handle(to, -tangent(i + 1) * len, corners[i]),
            )
        };
        // Spend vertices on turns. The cross product is the handle's
        // distance from the chord in tiles, multiplied by the chord length.
        let deviation = chord
            .perp_dot(a - from)
            .abs()
            .max(chord.perp_dot(b - to).abs());
        let steps = if deviation > 0.03 * len {
            8
        } else if deviation > 0.004 * len {
            3
        } else {
            1
        };
        for k in 1..steps {
            let t = k as f32 / steps as f32;
            let mid = a.lerp(b, t);
            curve.push(
                from.lerp(a, t)
                    .lerp(mid, t)
                    .lerp(mid.lerp(b.lerp(to, t), t), t),
            );
        }
        curve.push(to);
    }
    curve
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{Claim, BORDER_RADIUS};

    const BLUE: PlayerId = PlayerId(1);
    const RED: PlayerId = PlayerId(2);

    // Cross every row from west to east. Each edge must leave the previous
    // region, and each tile centre must still belong to the sim's owner.
    fn check_ownership(land: &Territory, paths: &[Contour]) {
        let half = land.half();
        for z in -half..=half {
            let y = z as f32;
            let mut crossings = Vec::new();
            for path in paths {
                for pair in path.points.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    assert!(a.is_finite() && a != b);
                    if (a.y > y) == (b.y > y) {
                        continue;
                    }
                    let x = a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y);
                    let (from, to) = if a.y < b.y {
                        (path.left, path.right)
                    } else {
                        (path.right, path.left)
                    };
                    crossings.push((x, from, to));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut owner = PlayerId::NEUTRAL;
            let mut iter = crossings.iter().peekable();
            for x in -half..=half + 1 {
                while iter.peek().is_some_and(|c| c.0 < x as f32) {
                    let &(_, from, to) = iter.next().unwrap();
                    assert_eq!(owner, from, "overlap near ({x}, {z}) {crossings:?}");
                    owner = to;
                }
                assert_eq!(
                    owner,
                    land.owner(x, z).unwrap_or(PlayerId::NEUTRAL),
                    "wrong side at ({x}, {z}) {crossings:?} {:?}",
                    land.claims()
                );
            }
        }
    }

    fn checked(half: i32, claims: &[Claim]) -> Vec<Contour> {
        let land = Territory::compute(half, claims);
        let paths = contours(&land);
        check_ownership(&land, &paths);
        paths
    }

    #[test]
    fn isolated_cities_stay_round_as_their_reach_grows() {
        for radius in [BORDER_RADIUS, BORDER_RADIUS + 4.] {
            let city = Claim {
                radius,
                ..Claim::new(1, BLUE, 0., 0.)
            };
            let paths = checked(60, &[city]);
            assert_eq!(paths.len(), 1);
            let points = &paths[0].points;
            assert_eq!(points.first(), points.last());
            for p in points {
                assert!((p.length() - radius).abs() < 0.15, "{p} at {radius}");
            }
        }
    }

    #[test]
    fn friendly_cities_join_in_one_smooth_closed_loop_after_a_temple_push() {
        let city = Claim::new(1, BLUE, -18., -15.);
        let mut claims = [city, Claim::new(2, BLUE, 18., -15.)];
        shared::push_borders(
            &mut claims,
            &[shared::Bastion {
                owner: BLUE,
                x: -13.,
                z: -10.,
                tiles: 2.,
            }],
        );
        let paths = checked(50, &claims);
        assert_eq!(paths.len(), 1);
        let points = &paths[0].points;
        assert_eq!(points.first(), points.last());
        for triple in points.windows(3) {
            let turn = (triple[1] - triple[0])
                .angle_to(triple[2] - triple[1])
                .abs();
            assert!(turn < 0.4, "sharp turn {turn} at {triple:?}");
        }
    }

    #[test]
    fn rivals_share_one_border_and_both_outer_arcs_join_it_exactly() {
        let cities = [Claim::new(1, BLUE, -15., 0.), Claim::new(2, RED, 15., 0.)];
        let paths = checked(60, &cities);
        assert_eq!(paths.len(), 3);
        let mut shared = paths.iter().filter(|path| !path.right.is_neutral());
        let seam = shared.next().unwrap();
        assert!(shared.next().is_none());
        // Blue has the older claim and owns the ties at x=0.
        assert_eq!((seam.left, seam.right), (RED, BLUE));
        assert!(seam.points.iter().all(|p| (0.0..1.).contains(&p.x)));
        for p in [seam.points.first(), seam.points.last()] {
            assert!(paths
                .iter()
                .all(|path| path.points.first() == p || path.points.last() == p));
        }
    }

    #[test]
    fn a_frontier_extends_only_the_near_edge_and_yields_to_a_town() {
        let city = Claim::new(1, BLUE, 0., 0.);
        for (x, z) in [(17., 0.), (19., 0.), (19.5, 0.), (13., -13.5)] {
            let castle = Claim::frontier(&[city], 2, BLUE, x, z).unwrap();
            let paths = checked(50, &[city, castle]);
            assert_eq!(paths.len(), 1);
            let points = &paths[0].points;
            assert_eq!(points.first(), points.last());
            assert!(points.iter().all(|p| p.x >= -BORDER_RADIUS - 0.2));
            if x == 19. {
                assert!(points.iter().any(|p| p.x > BORDER_RADIUS + 2.8));
            }
            checked(70, &[city, castle, Claim::new(3, RED, 46., 0.)]);
        }
    }

    #[test]
    fn diagonal_near_miss_leaves_a_gap_between_empires() {
        let city = Claim::new(1, BLUE, -22., -5.);
        let castle = Claim::frontier(&[city], 2, BLUE, -3., -4.).unwrap();
        let rival = Claim::new(3, RED, 23., 9.);
        let paths = checked(60, &[city, castle, rival]);
        assert_eq!(paths.len(), 2);
        for path in paths {
            assert_eq!(path.points.first(), path.points.last());
            assert!(path
                .points
                .iter()
                .all(|p| p.distance(Vec2::new(2.5, -0.5)) > 0.1));
        }
    }

    #[test]
    fn skewed_borders_respect_tile_ownership_through_first_contact() {
        let city = Claim::new(1, BLUE, -15.5, -10.5);
        let other = Claim::new(2, RED, 17., 21.);
        for reach in [0., 1., 2., 3., 4.] {
            let pushed = Claim {
                radius: BORDER_RADIUS + reach,
                ..city
            };
            for rival in [
                other,
                Claim {
                    owner: BLUE,
                    ..other
                },
            ] {
                checked(48, &[pushed, rival]);
            }
        }
    }

    #[test]
    fn unequal_claims_three_way_junctions_and_map_edges() {
        let wide = Claim {
            radius: 24.,
            ..Claim::new(1, BLUE, -18., -15.)
        };
        let red = Claim::new(2, RED, 18., -15.);
        let third = Claim::new(3, PlayerId(3), 0., 21.);
        checked(50, &[wide, red]);
        checked(50, &[wide, red, third]);
        checked(28, &[wide, red, third]);
        checked(60, &[wide, Claim::new(4, RED, -18., -15.)]);
        assert!(checked(10, &[]).is_empty());
    }
}
