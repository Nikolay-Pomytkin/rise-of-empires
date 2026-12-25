//! Resolve hover and right click together. Only targets actually picked
//! through the fog can produce a cursor, a marker or an explanation.
use super::*;
use crate::cursor::OrderCursor;
use crate::fog::{FogOfWar, Knowledge};
use crate::session::MatchInfo;
use shared::{Domain, EntitySnapshot, QueueKind, UnitType, WorldSnapshot};

/// Keep the nearest of each class in the same traversal as ordinary hover.
/// Fish and friendly buildings can be picked underneath a unit, and anything
/// underneath aircraft, which nobody on the ground can be sent after.
#[derive(Default)]
pub(super) struct Hits {
    pub(super) object: Option<EntityId>,
    pub(super) flight: Option<EntityId>,
    building: Option<EntityId>,
    fish: Option<EntityId>,
}

pub(super) fn pick(visuals: &Query<(&SimVisual, &Transform)>, world: Vec2) -> Hits {
    let mut hits = Hits::default();
    let (mut object, mut building, mut fish) = (f32::MAX, f32::MAX, f32::MAX);
    let mut flight = f32::MAX;
    for (visual, transform) in visuals {
        if !visual.revealed {
            continue;
        }
        if let EntityType::ResourceNode(kind) = visual.kind {
            if kind != shared::ResourceType::Food {
                continue;
            }
        }
        let Some(d) = visual.pick_distance(transform.translation.truncate(), world) else {
            continue;
        };
        match visual.kind {
            EntityType::ResourceNode(shared::ResourceType::Food) if d < fish => {
                hits.fish = Some(visual.sim_id);
                fish = d;
            }
            EntityType::ResourceNode(_) => {}
            _ if visual.flies() => {
                if d < flight {
                    hits.flight = Some(visual.sim_id);
                    flight = d;
                }
            }
            _ => {
                if d < object {
                    hits.object = Some(visual.sim_id);
                    object = d;
                }
                if matches!(visual.kind, EntityType::Building(_)) && d < building {
                    hits.building = Some(visual.sim_id);
                    building = d;
                }
            }
        }
    }
    hits
}

#[derive(Default)]
pub(super) struct Intent {
    pub cursor: OrderCursor,
    pub notice: Option<&'static str>,
    pub commands: Vec<GameCommand>,
    /// Wait for release, so the same press can turn into a formation drag.
    pub move_ground: bool,
    pub rally_ground: bool,
}

impl Intent {
    fn blocked(message: &'static str) -> Self {
        Self {
            cursor: OrderCursor::Blocked,
            notice: Some(message),
            ..default()
        }
    }

    fn one(cursor: OrderCursor, command: GameCommand) -> Self {
        Self {
            cursor,
            commands: vec![command],
            ..default()
        }
    }

    fn ground() -> Self {
        Self {
            move_ground: true,
            ..default()
        }
    }
}

pub(super) fn resolve(
    session: &SimSession,
    selection: &SelectionState,
    hits: Hits,
    grid: Vec2,
    fog: Option<&FogOfWar>,
) -> Intent {
    let (Some(info), Some(snapshot)) = (&session.info, &session.current) else {
        return default();
    };
    let me = selection.active_player;
    let find = |id| lookup(snapshot, id);
    let units = || {
        selection
            .selected
            .iter()
            .filter_map(|&id| find(id))
            .filter(|e| {
                e.owner == Some(me)
                    && e.inside.is_none()
                    && e.air.is_none()
                    && matches!(e.entity_type, EntityType::Unit(_))
            })
    };
    let has = |kind| units().any(|e| e.entity_type == EntityType::Unit(kind));
    let building = hits.building.and_then(find).filter(|e| e.owner == Some(me));
    if units().next().is_none() {
        let bases = sorties::bases_of(snapshot, &selection.selected, me);
        if !bases.is_empty() {
            return raid(session, me, bases, (hits.object, grid), fog);
        }
        return rally(session, selection, building, grid);
    }
    // A resource order moves the other selected units to the same point.
    let resource = hits
        .fish
        .filter(|_| has(UnitType::FishingBoat))
        .map(|id| (UnitType::FishingBoat, id))
        .or_else(|| {
            let site = crate::rare_sites::site_at(info, grid)?;
            let (x, z) = site.at();
            (has(UnitType::Merchant)
                && fog?.shows(me, None, x, z)
                && snapshot
                    .players
                    .iter()
                    .any(|p| p.id == me && info.rare_revealed(&p.current_age.0, site.rare)))
            .then_some((UnitType::Merchant, site.id))
        });
    if let Some((kind, target)) = resource {
        return gather(snapshot, selection, kind, target, grid);
    }
    if let Some(target) = hits.object.filter(|&id| enemy_of(Some(snapshot), id, me)) {
        if finished_wonder(session, Some(snapshot), target) {
            // This is still a move, just as it was before the hint.
            return Intent {
                notice: Some("Completed wonders cannot be attacked"),
                ..Intent::ground()
            };
        }
        // Direct attacks include citizens. The A-key order excludes them.
        if !units().any(|unit| match unit.entity_type {
            EntityType::Unit(kind) => info
                .unit_def_of(unit.owner, kind)
                .is_some_and(|def| def.fights()),
            _ => false,
        }) {
            return Intent::blocked("These units cannot attack");
        }
        return Intent::one(
            OrderCursor::Attack,
            GameCommand::Attack {
                entities: selection.selected.clone(),
                target,
            },
        );
    }
    match building {
        Some(b) => at_building(info, snapshot, selection, b),
        None => Intent::ground(),
    }
}

/// Air bases: a right click on an enemy sends a raid at it.
fn raid(
    session: &SimSession,
    me: PlayerId,
    bases: Vec<EntityId>,
    (under, grid): (Option<EntityId>, Vec2),
    fog: Option<&FogOfWar>,
) -> Intent {
    if !under.is_some_and(|id| enemy_of(session.current.as_ref(), id, me)) {
        return Intent {
            notice: Some("Right-click an enemy to raid it, or press R or C and click a place"),
            ..default()
        };
    }
    let pointer = Some((under, grid));
    let Some(aim) = sorties::aimed(Armed::Raid, session, me, &bases, pointer, fog) else {
        return default();
    };
    match aim.problem {
        Some(problem) => Intent::blocked(problem),
        None => Intent::one(
            OrderCursor::Attack,
            sorties::order(Armed::Raid, bases, aim.at, false),
        ),
    }
}

fn rally(
    session: &SimSession,
    selection: &SelectionState,
    building: Option<&EntitySnapshot>,
    grid: Vec2,
) -> Intent {
    let trainers = trainers_only(session, selection);
    if trainers.is_empty() {
        return Intent {
            notice: Some("Select units to give an order"),
            ..default()
        };
    }
    let mut intent = Intent {
        rally_ground: building.is_none(),
        ..default()
    };
    for trainer in trainers {
        let rally = match building {
            Some(b) if b.id == trainer => None,
            Some(b) => Some(RallyPoint::Building(b.id)),
            None => Some(RallyPoint::Ground {
                x: grid.x,
                z: grid.y,
            }),
        };
        intent.commands.push(GameCommand::SetRally {
            building: trainer,
            rally,
        });
    }
    intent
}

fn gather(
    snapshot: &WorldSnapshot,
    selection: &SelectionState,
    kind: UnitType,
    target: EntityId,
    grid: Vec2,
) -> Intent {
    let (group, others): (Vec<_>, Vec<_>) = selection.selected.iter().copied().partition(|&id| {
        lookup(snapshot, id).is_some_and(|e| e.entity_type == EntityType::Unit(kind))
    });
    let mut intent = if kind == UnitType::FishingBoat {
        Intent::one(
            OrderCursor::Fish,
            GameCommand::Fish {
                boats: group,
                node: target,
            },
        )
    } else {
        let me = selection.active_player;
        if crate::rare_sites::assigned(snapshot, me, target)
            .next()
            .is_some()
        {
            return Intent::blocked("You already have a merchant assigned to this site");
        }
        // Leave the rest of the selection's merchants at their posts.
        // Prefer one without a site and keep selection order on ties.
        let Some(merchant) = group
            .iter()
            .filter_map(|&id| lookup(snapshot, id))
            .filter(|e| e.owner == Some(me) && e.inside.is_none())
            .min_by_key(|e| e.merchant.is_some())
        else {
            return default();
        };
        Intent::one(
            OrderCursor::Trade,
            GameCommand::Exploit {
                merchants: vec![merchant.id],
                site: target,
            },
        )
    };
    if !others.is_empty() {
        intent.commands.push(GameCommand::Move {
            entities: others,
            target_x: grid.x,
            target_z: grid.y,
            facing: None,
        });
    }
    intent
}

/// A single click can send soldiers inside and citizens to the walls for
/// repairs. Resolve both groups before deciding which cue to show.
fn at_building(
    info: &MatchInfo,
    snapshot: &WorldSnapshot,
    selection: &SelectionState,
    b: &EntitySnapshot,
) -> Intent {
    let find = |id| lookup(snapshot, id);
    let EntityType::Building(kind) = b.entity_type else {
        return default();
    };
    let Some(def) = info.building_def(kind) else {
        return default();
    };
    let settled = b.construction.is_none() && b.assimilating.is_none();
    if settled && def.trade_post {
        let (caravans, rest): (Vec<_>, Vec<_>) =
            selection.selected.iter().copied().partition(|&id| {
                find(id).is_some_and(|e| e.entity_type == EntityType::Unit(UnitType::Caravan))
            });
        if !caravans.is_empty() {
            let mut intent = Intent::one(
                OrderCursor::Trade,
                GameCommand::Trade { caravans, to: b.id },
            );
            if !rest.is_empty() {
                intent.commands.push(GameCommand::Work {
                    entities: rest,
                    building: b.id,
                });
            }
            return intent;
        }
    }
    let (inside, rest): (Vec<_>, Vec<_>) = selection
        .selected
        .iter()
        .copied()
        .partition(|&id| settled && find(id).is_some_and(|unit| goes_inside(def, unit)));
    let mut intent = Intent::default();
    if !inside.is_empty() {
        // Admission is decided on arrival. A full castle can empty on the
        // way, so keep the order and report current capacity only.
        let (room, full) = room_inside(def, b, snapshot);
        intent.cursor = if def.garrison.is_some() {
            OrderCursor::Shield
        } else {
            OrderCursor::Work
        };
        if room == 0 {
            intent.notice = Some(full);
        } else if inside.len() > room {
            intent.notice = Some("Limited room inside");
        }
        intent.commands.push(GameCommand::Garrison {
            entities: inside,
            building: b.id,
        });
    }
    if !rest.is_empty() {
        let citizens = rest
            .iter()
            .filter_map(|&id| find(id))
            .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen));
        let repair = settled && b.health.is_some_and(|(hp, max)| hp < max);
        let has_citizen = citizens.clone().next().is_some();
        if has_citizen && (repair || (b.construction.is_some() && b.assimilating.is_none())) {
            intent.cursor = OrderCursor::Hammer;
        } else if let Some(work) = b.workplace.as_ref().filter(|_| {
            def.work.is_some_and(|w| w.workers == UnitType::Citizen)
                && b.construction.is_none()
                && has_citizen
        }) {
            let incoming = citizens
                .filter(|e| {
                    !e.citizen.as_ref().is_some_and(|c| {
                        c.building == Some(b.id)
                            && matches!(
                                c.activity,
                                shared::CitizenActivity::Working | shared::CitizenActivity::ToWork
                            )
                    })
                })
                .count();
            let room = work.slots.saturating_sub(work.workers) as usize;
            if room == 0 && incoming > 0 {
                return Intent::blocked("Workplace full");
            }
            if incoming > room {
                intent.notice = Some("Only some workers will fit");
            }
            intent.cursor = match kind {
                BuildingType::Farm => OrderCursor::Wheat,
                BuildingType::LumberCamp => OrderCursor::Axe,
                BuildingType::Mine => OrderCursor::Pickaxe,
                _ => OrderCursor::Work,
            };
        } else if intent.commands.is_empty() {
            return Intent::blocked(if b.assimilating.is_some() {
                "Building still assimilating"
            } else if def.work_inside().is_some() {
                "Only scholars can return here"
            } else {
                "These units cannot work here"
            });
        }
        intent.commands.push(GameCommand::Work {
            entities: rest,
            building: b.id,
        });
    }
    intent
}

fn room_inside(
    def: &shared::BuildingDef,
    building: &EntitySnapshot,
    world: &WorldSnapshot,
) -> (usize, &'static str) {
    let held = world
        .entities
        .iter()
        .filter(|unit| unit.inside == Some(building.id))
        .count();
    if let Some(garrison) = &def.garrison {
        return (
            (garrison.capacity as usize).saturating_sub(held),
            "Garrison currently full",
        );
    }
    let work = def
        .work_inside()
        .expect("goes_inside requires a garrison or an indoor workplace");
    let training = building
        .production_queue
        .iter()
        .flat_map(|q| &q.items)
        .filter(|item| item.kind == QueueKind::Unit(work.workers))
        .count();
    (
        (work.slots as usize).saturating_sub(held + training),
        "No free scholar seats",
    )
}

/// Movement may take the group as far as the shore. Never suppress that
/// movement or disclose the terrain of a destination still under the fog.
pub(super) fn travel_warning(
    info: &MatchInfo,
    snapshot: &WorldSnapshot,
    me: PlayerId,
    selected: &[EntityId],
    to: Vec2,
    fog: Option<&FogOfWar>,
) -> Option<&'static str> {
    let map = info.map();
    if !map.on_map(to.x, to.y) {
        return Some("Destination outside the map");
    }
    if fog?.at(to.x, to.y) == Knowledge::Unexplored {
        return None;
    }
    let land = map.is_land(to.x, to.y);
    let dock = !land
        && snapshot.entities.iter().any(|e| {
            e.owner == Some(me)
                && e.entity_type == EntityType::Building(BuildingType::Dockyard)
                && e.construction.is_none()
        });
    for id in selected {
        let Some(unit) = lookup(snapshot, *id).filter(|u| u.owner == Some(me)) else {
            continue;
        };
        let EntityType::Unit(kind) = unit.entity_type else {
            continue;
        };
        let ship = info.unit_def(kind).is_some_and(|d| d.domain == Domain::Sea);
        if ship && land {
            return Some("Ships stop at the shore");
        }
        if !ship && !land && !dock {
            return Some("Build a dockyard to cross water");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_piece;
    use shared::{BuildingType::*, EntityType::*, UnitType::*};

    fn fixture(worker: UnitType, kind: BuildingType) -> SimSession {
        let mut s = SimSession::default();
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..default()
        };
        s.info = Some(MatchInfo::new(1, &setup, default()));
        let mut snap = WorldSnapshot::new(10);
        snap.entities = vec![
            scene_piece(EntityId(1), PlayerId(1), Unit(worker), 0., 0.),
            scene_piece(EntityId(2), PlayerId(1), Building(kind), 1., 0.),
        ];
        s.current = Some(snap);
        s
    }

    fn order(s: &SimSession, selected: &[u64]) -> Intent {
        let id = EntityId(2);
        let selection = SelectionState {
            selected: selected.iter().copied().map(EntityId).collect(),
            ..default()
        };
        resolve(
            s,
            &selection,
            Hits {
                object: Some(id),
                building: Some(id),
                ..default()
            },
            Vec2::ZERO,
            None,
        )
    }

    #[test]
    fn hidden_targets_cannot_offer_an_action_even_under_the_pointer() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        for (id, kind) in [
            (1, Unit(Infantry)),
            (2, Building(Castle)),
            (3, ResourceNode(shared::ResourceType::Food)),
        ] {
            world.spawn((
                SimVisual {
                    sim_id: EntityId(id),
                    kind,
                    revealed: false,
                    pick: Rect::from_center_size(Vec2::ZERO, Vec2::splat(24.0)),
                    occludes: false,
                },
                Transform::default(),
            ));
        }
        let at_pointer = |visuals: Query<(&SimVisual, &Transform)>| pick(&visuals, Vec2::ZERO);
        let hidden = world.run_system_once(at_pointer).unwrap();
        assert_eq!(
            (hidden.object, hidden.building, hidden.fish),
            (None, None, None)
        );
        for mut visual in world.query::<&mut SimVisual>().iter_mut(&mut world) {
            visual.revealed = true;
        }
        let shown = world.run_system_once(at_pointer).unwrap();
        assert!(shown.object.is_some());
        assert_eq!(shown.building, Some(EntityId(2)));
        assert_eq!(shown.fish, Some(EntityId(3)));
    }

    #[test]
    fn training_scholars_reserve_seats_but_a_return_order_still_goes_through() {
        let mut s = fixture(Citizen, University);
        assert_eq!(order(&s, &[1]).cursor, OrderCursor::Blocked);
        let snap = s.current.as_mut().unwrap();
        snap.entities[0].vocation = Some(Scholar);
        snap.entities[1].production_queue = Some(shared::ProductionQueueState {
            items: vec![
                shared::QueueItem {
                    kind: QueueKind::Unit(Scholar),
                    ticks_remaining: 5,
                    total_ticks: 10,
                };
                6
            ],
            ..default()
        });
        let full = order(&s, &[1]);
        assert_eq!(full.notice, Some("No free scholar seats"));
        assert!(matches!(
            full.commands.as_slice(),
            [GameCommand::Garrison { .. }]
        ));
        s.current.as_mut().unwrap().entities[1]
            .production_queue
            .as_mut()
            .unwrap()
            .items
            .pop();
        assert_eq!(order(&s, &[1]).notice, None);
    }

    #[test]
    fn building_selection_keeps_the_ground_arrow_without_ordering_a_move() {
        for (kind, can_rally) in [(Farm, false), (Barracks, true)] {
            let s = fixture(Citizen, kind);
            let selection = SelectionState {
                selected: vec![EntityId(2)],
                ..default()
            };
            let click = resolve(&s, &selection, Hits::default(), Vec2::ZERO, None);
            assert_eq!(click.cursor, OrderCursor::Arrow);
            assert!(!click.move_ground);
            assert_eq!(click.rally_ground, can_rally);
            assert_eq!(
                matches!(click.commands.as_slice(), [GameCommand::SetRally { .. }]),
                can_rally
            );
        }
    }

    #[test]
    fn workplace_cursor_follows_repair_and_construction_even_when_full() {
        for (kind, cursor) in [
            (Farm, OrderCursor::Wheat),
            (Mine, OrderCursor::Pickaxe),
            (LumberCamp, OrderCursor::Axe),
            (OilWell, OrderCursor::Work),
        ] {
            let mut s = fixture(Citizen, kind);
            fn b(s: &mut SimSession) -> &mut EntitySnapshot {
                &mut s.current.as_mut().unwrap().entities[1]
            }
            b(&mut s).workplace = Some(shared::WorkplaceState {
                resource: shared::ResourceType::Food,
                workers: 0,
                slots: 1,
                city_boost: 0,
                nodes: vec![],
            });
            assert_eq!(order(&s, &[1]).cursor, cursor);
            b(&mut s).workplace.as_mut().unwrap().workers = 1;
            let full = order(&s, &[1]);
            assert_eq!(full.notice, Some("Workplace full"));
            assert!(full.commands.is_empty());
            b(&mut s).health = Some((90, 100));
            assert_eq!(order(&s, &[1]).cursor, OrderCursor::Hammer);
            b(&mut s).construction = Some(0.1);
            assert_eq!(order(&s, &[1]).cursor, OrderCursor::Hammer);
            b(&mut s).assimilating = Some(10);
            assert_eq!(order(&s, &[1]).cursor, OrderCursor::Blocked);
        }
    }

    #[test]
    fn full_garrison_is_advisory_and_mixed_group_still_repairs() {
        let mut s = fixture(Infantry, Castle);
        let world = s.current.as_mut().unwrap();
        world
            .entities
            .push(scene_piece(EntityId(3), PlayerId(1), Unit(Citizen), 0., 0.));
        for id in 4..14 {
            let mut held = scene_piece(EntityId(id), PlayerId(1), Unit(Infantry), 0., 0.);
            held.inside = Some(EntityId(2));
            world.entities.push(held);
        }
        let full = order(&s, &[1]);
        assert_eq!(full.cursor, OrderCursor::Shield);
        assert_eq!(full.notice, Some("Garrison currently full"));
        assert!(matches!(
            full.commands.as_slice(),
            [GameCommand::Garrison { .. }]
        ));
        s.current.as_mut().unwrap().entities[1].health = Some((45, 80));
        let split = order(&s, &[1, 3]);
        assert_eq!(split.cursor, OrderCursor::Hammer);
        assert!(matches!(split.commands.as_slice(), [
                GameCommand::Garrison { entities: soldiers, .. },
                GameCommand::Work { entities: workers, .. },
            ] if soldiers == &[EntityId(1)] && workers == &[EntityId(3)]));
    }

    #[test]
    fn attack_uses_direct_attack_eligibility_and_respects_completed_wonders() {
        let mut s = fixture(Citizen, GreatLibrary);
        s.current.as_mut().unwrap().entities[1].owner = Some(PlayerId(2));
        assert!(order(&s, &[1]).move_ground);
        s.current.as_mut().unwrap().entities[1].construction = Some(0.5);
        let attack = order(&s, &[1]);
        assert_eq!(attack.cursor, OrderCursor::Attack);
        assert!(matches!(
            attack.commands.as_slice(),
            [GameCommand::Attack {
                target: EntityId(2),
                ..
            }]
        ));
        s.current.as_mut().unwrap().entities[0].entity_type = Unit(Scout);
        assert_eq!(order(&s, &[1]).cursor, OrderCursor::Blocked);
    }

    #[test]
    fn aircraft_give_way_to_whatever_is_under_them() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let mut put = |id, kind, away: f32| {
            world.spawn((
                SimVisual {
                    sim_id: EntityId(id),
                    kind,
                    revealed: true,
                    pick: Rect::from_center_size(Vec2::ZERO, Vec2::splat(60.0)),
                    occludes: false,
                },
                Transform::from_xyz(away, 0., 0.),
            ));
        };
        put(1, Unit(Squadron), 0.);
        put(2, Building(Castle), 20.);
        let at = |x: f32| {
            move |visuals: Query<(&SimVisual, &Transform)>| pick(&visuals, Vec2::new(x, 0.))
        };
        let both = world.run_system_once(at(2.)).unwrap();
        assert_eq!(both.object, Some(EntityId(2)));
        assert_eq!(both.flight, Some(EntityId(1)));
        let alone = world.run_system_once(at(-20.)).unwrap();
        assert_eq!((alone.object, alone.flight), (None, Some(EntityId(1))));
    }

    #[test]
    fn a_right_click_on_an_enemy_with_an_airfield_selected_raids_it() {
        use sorties::tests::{airfield, squadron};
        let mut s = fixture(Citizen, OilWell);
        let snap = s.current.as_mut().unwrap();
        let mut well = snap.entities.pop().unwrap();
        well.owner = Some(PlayerId(2));
        well.position = [30., 0., 10.];
        let mut me = crate::dev_capture::scene_player(PlayerId(1), "industrial_age");
        me.resources.oil = 100;
        snap.players = vec![me];
        snap.entities = vec![
            airfield(1, 0.),
            well,
            squadron(3, 1, shared::AirPhase::Ready),
        ];
        let raid = order(&s, &[1]);
        assert_eq!(raid.cursor, OrderCursor::Attack);
        assert!(!raid.move_ground);
        assert!(matches!(
            raid.commands.as_slice(),
            [GameCommand::Raid { bases, target_x, target_z, squadrons: None }]
                if bases == &[EntityId(1)] && (*target_x, *target_z) == (30., 10.)
        ));
        // One that would come to nothing says why, and is not sent.
        let snap = s.current.as_mut().unwrap();
        snap.entities[2].air.as_mut().unwrap().phase = shared::AirPhase::Rearming;
        let none = order(&s, &[1]);
        assert_eq!(none.cursor, OrderCursor::Blocked);
        assert!(none.commands.is_empty());
        // Open ground is nothing to raid.
        let selection = SelectionState {
            selected: vec![EntityId(1)],
            ..default()
        };
        let ground = resolve(&s, &selection, Hits::default(), Vec2::ZERO, None);
        assert!(ground.commands.is_empty() && !ground.move_ground);
    }

    #[test]
    fn only_one_merchant_goes_and_an_own_assignment_blocks_a_second() {
        let mut s = fixture(Merchant, Market);
        let snap = s.current.as_mut().unwrap();
        let site = EntityId(100);
        let camp = |site, deployed| Some(shared::MerchantState { site, deployed });
        snap.entities[0].merchant = camp(EntityId(99), true);
        snap.entities.push(scene_piece(
            EntityId(3),
            PlayerId(1),
            Unit(Merchant),
            0.,
            0.,
        ));
        let mut rival = scene_piece(EntityId(4), PlayerId(2), Unit(Merchant), 0., 0.);
        rival.merchant = camp(site, true);
        snap.entities.push(rival);
        let selection = SelectionState {
            selected: vec![EntityId(1), EntityId(3)],
            ..default()
        };
        let click =
            |snapshot: &WorldSnapshot| gather(snapshot, &selection, Merchant, site, Vec2::ZERO);
        assert!(matches!(click(snap).commands.as_slice(),
            [GameCommand::Exploit { merchants, site: target }]
            if merchants == &[EntityId(3)] && *target == site));
        for deployed in [false, true] {
            snap.entities[2].merchant = camp(site, deployed);
            let intent = click(snap);
            assert_eq!(intent.cursor, OrderCursor::Blocked);
            assert!(intent.commands.is_empty() && intent.notice.is_some());
        }
    }

    #[test]
    fn only_fishing_boats_fish_and_ground_clicks_stay_clear() {
        let mut s = fixture(FishingBoat, Farm);
        s.current.as_mut().unwrap().entities.push(scene_piece(
            EntityId(3),
            PlayerId(1),
            Unit(Warship),
            0.,
            0.,
        ));
        let selection = SelectionState {
            selected: vec![EntityId(1), EntityId(3)],
            ..default()
        };
        let intent = resolve(
            &s,
            &selection,
            Hits {
                fish: Some(EntityId(10)),
                ..default()
            },
            Vec2::ZERO,
            None,
        );
        assert_eq!(intent.cursor, OrderCursor::Fish);
        assert!(matches!(intent.commands.as_slice(), [
                GameCommand::Fish { boats, .. },
                GameCommand::Move { entities, .. },
            ] if boats == &[EntityId(1)] && entities == &[EntityId(3)]));
        assert!(resolve(&s, &selection, Hits::default(), Vec2::ZERO, None).move_ground);
    }

    #[test]
    fn terrain_hints_do_not_scout_and_depend_on_a_finished_dockyard() {
        let mut s = fixture(Infantry, Dockyard);
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Islands,
            ..default()
        };
        let info = MatchInfo::new(1, &setup, default());
        let mut fog = FogOfWar::new(info.map().half(), default(), default());
        let water = Vec2::from(
            info.map()
                .nearest_for(shared::Domain::Sea, 0., 0., info.map().half())
                .unwrap(),
        );
        let warn = |s: &SimSession, fog: &FogOfWar| {
            travel_warning(
                &info,
                s.current.as_ref().unwrap(),
                PlayerId(1),
                &[EntityId(1)],
                water,
                Some(fog),
            )
        };
        s.current.as_mut().unwrap().entities[1].construction = Some(0.9);
        assert_eq!(warn(&s, &fog), None);
        fog.reveal_all = true;
        assert!(warn(&s, &fog).is_some());
        s.current.as_mut().unwrap().entities[1].construction = None;
        assert_eq!(warn(&s, &fog), None);
    }
}
