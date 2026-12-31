//! Only the column in an idle sheet changes. Keep the artist's foot and
//! prop contacts, the unit's heading, and the clock shared with transitions.
use super::{locomotion::beat_offset, CitizenVisual, UnitLook};
use crate::render::SheetAnim;
use shared::{CitizenActivity, EntitySnapshot, UnitType};

pub(super) fn frame(unit: &CitizenVisual, entity: &EntitySnapshot, sheet: &SheetAnim) -> usize {
    let ordinary = (unit.clock * sheet.fps) as usize % sheet.frames;
    let Some((seconds, rest)) = rhythm(unit.kind, unit.look, entity) else {
        return ordinary;
    };
    let period = sheet.frames as f32 / sheet.fps;
    let elapsed = unit.clock - beat_offset(entity.id.0, period);
    if elapsed <= 0.0 {
        return ordinary;
    }
    let phase = cycle(entity.id.0, elapsed, seconds, rest);
    ((phase * sheet.frames as f32) as usize).min(sheet.frames - 1)
}

/// Seconds for a full motion, and the pose to linger on. The citizen's
/// chest is lowest at three quarters. The pack and reins settle at zero.
fn rhythm(kind: UnitType, look: UnitLook, entity: &EntitySnapshot) -> Option<(f32, f32)> {
    if entity.combat.is_some() {
        return None;
    }
    match kind {
        // A worker waiting for the way to clear can also be shown standing.
        UnitType::Citizen
            if entity
                .citizen
                .as_ref()
                .is_none_or(|c| c.activity == CitizenActivity::Idle) =>
        {
            Some((2.7, 0.75))
        }
        UnitType::Merchant if entity.merchant.is_none() => Some((2.1, 0.0)),
        // Only the early caravan is a mule. Later ones idle their engines.
        UnitType::Caravan if matches!(look, UnitLook::Era(1 | 2)) && entity.trade.is_none() => {
            Some((1.9, 0.0))
        }
        _ => None,
    }
}

fn cycle(id: u64, elapsed: f32, seconds: f32, rest: f32) -> f32 {
    // Retain the exact phase chosen at spawn or on returning to idle. Use
    // a different multiplier for pace so neighbours gradually drift apart.
    let start = (beat_offset(id, 1.) - rest).rem_euclid(1.);
    let pace = seconds * (0.87 + beat_offset(id.wrapping_mul(17), 0.26));
    // Every few cycles let the last one out more slowly, then pause at
    // rest. Sample elapsed time directly, including at low frame rates.
    let count = 2. + (id % 3) as f32;
    let time = (start + elapsed / pace) % (count + 0.4);
    let phase = if time < count - 1.0 {
        time.fract()
    } else {
        ((time - (count - 1.0)) / 1.18).min(1.0)
    };
    (rest + phase).fract()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{CitizenState, EntityId, EntityType, PlayerId};

    #[test]
    fn only_unoccupied_people_and_pack_animals_use_the_slower_clock() {
        let mut entity = crate::dev_capture::scene_piece(
            EntityId(3),
            PlayerId(1),
            EntityType::Unit(UnitType::Citizen),
            0.,
            0.,
        );
        use UnitType::*;
        for kind in UnitType::ALL {
            for era in 1..=4 {
                let allowed = matches!(kind, Citizen | Merchant) || (kind == Caravan && era <= 2);
                assert_eq!(rhythm(kind, UnitLook::Era(era), &entity).is_some(), allowed);
            }
        }
        entity.citizen = Some(CitizenState {
            activity: CitizenActivity::ToWork,
            building: Some(EntityId(5)),
            facing: None,
        });
        assert_eq!(rhythm(Citizen, UnitLook::Era(1), &entity), None);
        entity.merchant = Some(shared::MerchantState {
            site: EntityId(1),
            deployed: false,
        });
        assert_eq!(rhythm(Merchant, UnitLook::Era(1), &entity), None);
        entity.trade = Some(shared::TradeState {
            home: EntityId(10),
            away: EntityId(11),
            heading_away: true,
        });
        assert_eq!(rhythm(Caravan, UnitLook::Era(2), &entity), None);
        entity.citizen = None;
        entity.combat = Some(shared::CombatState {
            target: EntityId(4),
            strikes: 0,
            in_range: true,
        });
        assert_eq!(rhythm(Citizen, UnitLook::Era(1), &entity), None);
    }

    #[test]
    fn neighbours_keep_their_start_pose_then_drift_independently() {
        for (seconds, rest, frames) in [(2.7, 0.75, 12), (2.1, 0., 12), (1.9, 0., 12)] {
            let mut periods = std::collections::HashSet::new();
            for id in 1..=12 {
                let mut previous = cycle(id, 0., seconds, rest);
                assert!((previous - beat_offset(id, 1.)).abs() < 1e-6);
                let mut laps = Vec::new();
                for tick in 1..=900 {
                    let phase = cycle(id, tick as f32 / 60., seconds, rest);
                    assert!((0.0..1.0).contains(&phase));
                    let step = (phase - previous + 1.).fract();
                    assert!(step < 1. / frames as f32, "skipped or reversed a pose");
                    if phase < previous - 0.5 {
                        laps.push(tick);
                    }
                    previous = phase;
                }
                assert!(laps.len() >= 4);
                periods.insert(laps[1] - laps[0]);
            }
            assert!(periods.len() >= 5);
        }
    }
}
