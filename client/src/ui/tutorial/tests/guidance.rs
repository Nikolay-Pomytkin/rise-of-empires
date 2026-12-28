use super::*;
use crate::fog::FogOfWar;
use crate::render::placement_problem;
use crate::ui::tutorial::guidance::Suggestion;
use shared::BuildingType::{Farm, LumberCamp, Mine};

/// The city's sight alone, with nothing else explored.
fn city_sight(play: &Play) -> FogOfWar {
    let info = play.session.info.as_ref().unwrap();
    let mut fog = FogOfWar::new(info.map().half(), default(), default());
    let sight = info.building_def(BuildingType::TownCenter).unwrap().sight;
    let home = town::capital(&play.session).unwrap();
    fog.restamp(&[(Vec2::from(home), sight)]);
    fog
}

fn mark(hint: &mut Suggestion, play: &Play, kind: BuildingType, fog: &FogOfWar) -> Option<IVec2> {
    let session = &play.session;
    let step = hint.update(&play.tutorial, session, Some(kind), Some(fog), |_, _| true)?;
    assert_eq!(
        placement_problem(session, session.player, kind, step, Some(fog)),
        None
    );
    Some(step)
}

#[test]
fn one_citizen_and_the_suggested_sites_work_on_the_tutorial_map() {
    let mut play = Play::start(0);
    let fog = city_sight(&play);
    let mut hint = Suggestion::default();
    let citizens = town::citizens(&play.session);
    play.selected = vec![citizens[0]];
    play.tick();
    for (kind, builder) in [Farm, LumberCamp, Mine].into_iter().zip(citizens) {
        assert_eq!(play.goal(), Goal::Placed(kind));
        let before = play.session.next_sequence;
        let step = mark(&mut hint, &play, kind, &fog).expect("suggested site");
        assert_eq!(play.session.next_sequence, before);
        play.session.enqueue(GameCommand::Build {
            builders: vec![builder],
            building_type: kind,
            grid_x: step.x,
            grid_z: step.y,
        });
        play.tick();
        assert_eq!(mark(&mut hint, &play, kind, &fog), None);
        if kind != Farm {
            let id = play.building(kind);
            let snapshot = play.session.current.as_ref().unwrap();
            let site = snapshot.entities.iter().find(|e| e.id == id).unwrap();
            let work = site.workplace.as_ref().unwrap();
            let info = play.session.info.as_ref().unwrap();
            assert!(
                work.nodes.iter().any(|&id| {
                    let node = info.node(id).unwrap();
                    fog.explored_near(node.position[0], node.position[2], 0)
                }),
                "{kind:?} claimed no known nodes"
            );
        }
    }
    assert_eq!(play.goal(), Goal::Citizens(6));
}

#[test]
fn cancellation_skip_and_leaving_the_tutorial_clear_the_site() {
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(LumberCamp));
    let fog = city_sight(&play);
    let mut hint = Suggestion::default();
    let mut show = |play: &Play, placing| {
        let session = &play.session;
        hint.update(&play.tutorial, session, placing, Some(&fog), |_, _| true)
    };
    assert_eq!(show(&play, Some(Mine)), None);
    assert!(show(&play, Some(LumberCamp)).is_some());
    assert_eq!(show(&play, None), None);
    assert!(show(&play, Some(LumberCamp)).is_some());
    play.tutorial.phase = Phase::Over;
    assert_eq!(show(&play, Some(LumberCamp)), None);
    play.tutorial = Tutorial::default();
    assert_eq!(show(&play, Some(LumberCamp)), None);
}

#[test]
fn a_mine_needs_visible_ground_and_a_known_free_peak() {
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(Mine));
    let mut fog = city_sight(&play);
    let mut hint = Suggestion::default();
    let first = mark(&mut hint, &play, Mine, &fog).unwrap();
    // A remembered peak is no reason to point into fog.
    fog.restamp(&[]);
    play.tick();
    assert_eq!(mark(&mut hint, &play, Mine, &fog), None);
    // Scouting only the ground does not reveal a peak.
    fog.forget();
    let (x, z) = shared::grid_position(first.x, first.y);
    fog.restamp(&[(Vec2::new(x, z), 1.5)]);
    play.wait(1);
    assert_eq!(mark(&mut hint, &play, Mine, &fog), None);
    fog = city_sight(&play);
    play.wait(1);
    assert!(mark(&mut hint, &play, Mine, &fog).is_some());
    let info = play.session.info.as_ref().unwrap();
    let peaks = info
        .nodes()
        .iter()
        .filter(|n| n.resource == ResourceType::Stone);
    let world = play.session.current.as_mut().unwrap();
    world.tick += 1;
    let site = world
        .entities
        .iter_mut()
        .find_map(|e| e.workplace.as_mut())
        .unwrap();
    site.nodes = peaks.map(|n| n.id).collect();
    assert_eq!(mark(&mut hint, &play, Mine, &fog), None);
}

#[test]
fn an_occupied_site_is_replaced_and_a_shortfall_clears_the_mark() {
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(LumberCamp));
    let fog = city_sight(&play);
    let mut hint = Suggestion::default();
    let first = mark(&mut hint, &play, LumberCamp, &fog).unwrap();
    // Put a farm there instead. The lesson stays on wood.
    play.session.enqueue(GameCommand::Build {
        builders: town::citizens(&play.session),
        building_type: Farm,
        grid_x: first.x,
        grid_z: first.y,
    });
    play.tick();
    let game = &play.session;
    assert!(placement_problem(game, game.player, LumberCamp, first, Some(&fog)).is_some());
    let other = mark(&mut hint, &play, LumberCamp, &fog).unwrap();
    assert_ne!(other, first);
    let world = play.session.current.as_mut().unwrap();
    world.tick += 1;
    world.players[0].resources = ResourceBundle::ZERO;
    assert_eq!(mark(&mut hint, &play, LumberCamp, &fog), None);
}

#[test]
fn the_target_avoids_panels_and_stays_put_while_aiming() {
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(Mine));
    let fog = city_sight(&play);
    let mut hint = Suggestion::default();
    let initial = mark(&mut hint, &play, Mine, &fog).unwrap();
    let covered = shared::grid_position(initial.x, initial.y);
    let mut hint = Suggestion::default();
    let step = hint
        .update(
            &play.tutorial,
            &play.session,
            Some(Mine),
            Some(&fog),
            |x, z| (x, z) != covered,
        )
        .unwrap();
    assert_ne!(step, initial);
    play.tick();
    let unchanged = hint.update(
        &play.tutorial,
        &play.session,
        Some(Mine),
        Some(&fog),
        |_, _| panic!("searched again while a valid target was up"),
    );
    assert_eq!(unchanged, Some(step));
}
