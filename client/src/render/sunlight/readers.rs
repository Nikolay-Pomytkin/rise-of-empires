//! Replace the occupancy still only when the alternate sheet is ready.
//! The vanilla classroom system remains in charge of occupancy and fog.

use bevy::prelude::*;

use super::StudySun;
use crate::iso::grid_to_screen;
use crate::presentation::{Classroom, SimVisual};

const POSES: usize = 48;
const COLUMNS: usize = 18;
const SEATS: usize = super::super::CLASSROOMS.len();

fn places() -> &'static [[f32; 2]; SEATS] {
    static PLACES: std::sync::OnceLock<[[f32; 2]; SEATS]> = std::sync::OnceLock::new();
    PLACES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../assets/sunlight/seats.json"))
            .expect("seat positions")
    })
}

fn frame(seat: usize, building: u64, seconds: f64) -> Rect {
    // An entire lesson lasts about six seconds. Offset and pace are tied to
    // the seat so an arrival never synchronises the rest of the bench.
    let rate = [8.0, 7.2, 8.6, 7.6, 8.2, 7.0][seat];
    let phase = 17 * seat + 7 * (building % POSES as u64) as usize;
    let cell = seat * POSES + (phase + (seconds * rate) as usize) % POSES;
    let size = Vec2::new(80., 96.);
    let origin = Vec2::new((cell % COLUMNS) as f32, (cell / COLUMNS) as f32) * size;
    Rect::from_corners(origin, origin + size)
}

#[derive(Component, Default)]
pub(super) struct Readers(Vec<Entity>);

#[allow(clippy::too_many_arguments)]
pub(super) fn study(
    mut commands: Commands,
    sun: Res<StudySun>,
    time: Res<Time>,
    server: Res<AssetServer>,
    mut sheet: Local<Option<Handle<Image>>>,
    buildings: Query<&SimVisual>,
    mut classes: Query<(
        Entity,
        &ChildOf,
        &Classroom,
        &mut Sprite,
        Option<&mut Readers>,
    )>,
    mut pupils: Query<&mut Sprite, Without<Classroom>>,
) {
    if classes.is_empty() || (!sun.enabled && sheet.is_none()) {
        return;
    }
    for (entity, parent, class, mut still, previous) in &mut classes {
        let Ok(building) = buildings.get(parent.parent()) else {
            continue;
        };
        let handle = (sun.enabled && class.0 > 0)
            .then(|| {
                sheet
                    .get_or_insert_with(|| server.load("sunlight/readers.png"))
                    .clone()
            })
            .filter(|image| server.is_loaded_with_dependencies(image));
        let Some(image) = handle else {
            if let Some(mut old) = previous {
                for person in old.0.drain(..) {
                    commands.entity(person).despawn();
                }
                still.color.set_alpha(1.);
                commands.entity(entity).remove::<Readers>();
            }
            continue;
        };
        let mut new = Readers::default();
        let initial = previous.is_none();
        let mut previous = previous;
        let roster = previous.as_deref_mut().unwrap_or(&mut new);
        while roster.0.len() > class.0 {
            commands.entity(roster.0.pop().unwrap()).despawn();
        }
        for (i, &[x, y]) in places().iter().enumerate().take(class.0) {
            let rect = Some(frame(i, building.sim_id.0, time.elapsed_secs_f64()));
            if let Some(&reader) = roster.0.get(i) {
                if let Ok(mut sprite) = pupils.get_mut(reader) {
                    if sprite.rect != rect {
                        sprite.rect = rect;
                    }
                }
                continue;
            }
            let seat = grid_to_screen(x, y);
            // Compensate for the off-centre page in the sheet. Sort the
            // near end of a bench in front, still below passing pedestrians.
            let xy = seat + Vec2::new(-5., 18.);
            let reader = commands
                .spawn((
                    ChildOf(entity),
                    Sprite {
                        image: image.clone(),
                        custom_size: Some(Vec2::new(40., 48.)),
                        rect,
                        ..default()
                    },
                    Transform::from_translation(xy.extend(-seat.y * 0.000001)),
                ))
                .id();
            roster.0.push(reader);
        }
        if initial {
            still.color.set_alpha(0.);
            commands.entity(entity).insert(new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poses_stay_within_their_own_seat_and_do_not_restart_with_occupancy() {
        let mut centres = Vec::new();
        for (i, &[x, y]) in places().iter().enumerate() {
            assert!(!centres.contains(&[x, y]));
            centres.push([x, y]);
            let mut poses = std::collections::HashSet::new();
            for t in 0..360 {
                let rect = frame(i, u64::MAX, t as f64 / 24.);
                let n = rect.min.x as usize / 80 + rect.min.y as usize / 96 * COLUMNS;
                assert_eq!(n / POSES, i);
                assert!(rect.max.cmple(Vec2::new(1440., 1536.)).all());
                poses.insert(n);
            }
            assert_eq!(poses.len(), POSES);
        }
    }
}
