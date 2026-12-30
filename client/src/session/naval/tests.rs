use crate::arrows::{fly_arrows, loose_arrows, Arrow};
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::presentation::VisualMap;
use crate::session::SimSession;
use crate::sound::{Cue, WorldSound};
use bevy::prelude::*;
use shared::{PlayerId, UnitType};
use std::time::Duration;

// Put a destroyer six tiles from an enemy town and a damaged squadron
// three tiles abeam. The first hit will remove it from the snapshot.
fn engagement() -> (sim::SavedMatch, Vec2) {
    let setup = shared::SkirmishSetup {
        extra_humans: 1,
        map: shared::MapKind::Open,
        ..default()
    };
    let (mut game, starts) = sim::SimRuntime::start_match(20, 4242, &setup);
    game.step();
    let mut save = game.save().unwrap();
    let (x, z) = starts[1].start;
    let data = sim::GameData::embedded();
    save.players[0].researched_techs.push("galley_4".into());
    let ship = data.unit_defs.for_tier(UnitType::Warship, 4).unwrap();
    let plane = data.unit_defs.for_tier(UnitType::Squadron, 1).unwrap();
    save.next_id += 2;
    save.entities.push(sim::SavedEntity {
        id: save.next_id - 1,
        owner: Some(sim::Owner::new(PlayerId(1))),
        position: Some(sim::SimPosition::new(x - 6., z)),
        unit: Some(sim::Unit::from_def(ship)),
        health: Some(sim::Health::new(ship.hp)),
        mobility: Some(sim::Mobility(ship.domain)),
        combat_stats: Some(sim::CombatStats::from_def(ship)),
        combatant: Some(sim::Combatant {
            order: sim::CombatOrder::Attack(starts[1].town_center),
            ..default()
        }),
        ..default()
    });
    save.entities.push(sim::SavedEntity {
        id: save.next_id,
        owner: Some(sim::Owner::new(PlayerId(2))),
        position: Some(sim::SimPosition::new(x - 6., z + 3.)),
        unit: Some(sim::Unit::from_def(plane)),
        combat_stats: Some(sim::CombatStats::from_def(plane)),
        health: Some(sim::Health::new(1)),
        airborne: Some(sim::Airborne),
        squadron: Some(sim::Squadron {
            mission: sim::Mission::Cover { place: (x - 6., z) },
            heading: (1., 0.),
            fuel: 100,
            ..default()
        }),
        ..default()
    });
    (save, grid_to_screen(x, z))
}

#[test]
fn destroyer_volleys_from_damage_through_two_wire_updates_to_flight_and_sound() {
    let (original, town) = engagement();
    for (surface, flak, hidden) in [
        (true, true, false),
        (true, false, false),
        (false, true, false),
        (false, false, false),
        (true, true, true),
    ] {
        let mut save = original.clone();
        let ship = save
            .entities
            .iter_mut()
            .find(|e| e.id == save.next_id - 1)
            .unwrap();
        ship.combat_stats.as_mut().unwrap().cooldown_remaining = if surface { 0 } else { 5 };
        ship.combatant.as_mut().unwrap().flak_cooldown = if flak { 0 } else { 5 };
        let mut server = sim::SimRuntime::restore(&save).unwrap();
        let mut client = SimSession::default();
        client.start_remote(20, save.seed, &save.setup, PlayerId(1));
        client.keyframe(server.get_snapshot().unwrap().clone());
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<crate::render::curved_walls::CurvedWallNetwork>()
            .init_resource::<VisualMap>()
            .init_resource::<SelectionState>()
            .add_message::<WorldSound>()
            .insert_resource(State::new(GameState::InGame))
            .insert_non_send(client);
        let mut systems = Schedule::default();
        systems.add_systems((loose_arrows, fly_arrows).chain());
        let world = app.world_mut();
        let mut frame = |world: &mut World, ms| {
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(ms));
            systems.run(world);
            world
                .resource_mut::<Messages<WorldSound>>()
                .drain()
                .collect::<Vec<_>>()
        };
        assert!(frame(world, 0).is_empty());
        let mut updates = Vec::new();
        let mut first = None;
        for step in 0..2 {
            let old = server.get_snapshot().unwrap().clone();
            server.step();
            let now = server.get_snapshot().unwrap();
            if step == 0 {
                assert_eq!(now.naval_fire.len(), surface as usize + flak as usize);
                first = Some(now.clone());
            } else {
                assert!(now.naval_fire.is_empty());
            }
            let mut delta = protocol::diff(&old, now);
            delta.hash = Some(now.compute_hash());
            updates.push(protocol::decode(&protocol::encode(&delta)).unwrap());
        }
        assert!(world.non_send_mut::<SimSession>().bring_on(updates));
        if hidden {
            world.resource_mut::<SelectionState>().active_player = PlayerId(3);
            world.insert_resource(FogOfWar::new(256, default(), default()));
        }
        let reports = frame(world, 0);
        let guns = surface && !hidden;
        let bursts = flak && !hidden;
        let mut expected = Vec::new();
        if guns {
            expected.push(Cue::Gun);
        }
        if bursts {
            expected.push(Cue::Flak);
        }
        assert_eq!(reports.iter().map(|s| s.cue).collect::<Vec<_>>(), expected);
        assert_eq!(world.query::<&Arrow>().iter(world).count(), expected.len());
        if guns && bursts {
            assert!(reports[0].position.distance(reports[1].position) > 10.);
        }
        world.remove_resource::<FogOfWar>();
        // Redrawing, even after the fog opens, launches nothing a second time.
        assert!(frame(world, 149).is_empty());
        let high = frame(world, 2);
        assert_eq!(high.len(), bursts as usize);
        if bursts {
            assert_eq!(high[0].cue, Cue::Airburst);
            let sky = town + grid_to_screen(-6., 3.) + Vec2::Y * crate::aircraft::ALTITUDE;
            assert!(high[0].position.distance(sky) <= 52.1);
        }
        let low = frame(world, 81);
        assert_eq!(low.len(), guns as usize);
        if guns {
            assert_eq!(low[0].cue, Cue::Blast);
            assert_eq!(low[0].position, town + Vec2::Y * 18.);
        }
        // Reconnecting on the firing tick is a baseline, never a new volley.
        world.non_send_mut::<SimSession>().keyframe(first.unwrap());
        assert!(frame(world, 100).is_empty());
        assert_eq!(world.query::<&Arrow>().iter(world).count(), 0);
    }
}
