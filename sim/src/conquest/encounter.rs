//! One real-time battle of a single-player campaign. The local player
//! always has seat 1, even when an AI army invaded their province.
//! The encounter is kept with the match, never in the multiplayer setup.

use bevy_ecs::{prelude::*, system::RunSystemOnce};
use serde::{Deserialize, Serialize};
use shared::{
    AiDifficulty, BuildingType, EntityId, GameCommand, MapKind, MatchRules, Opening, PlayerId,
    Ruler, SkirmishSetup, StateHasher, UnitType, VictoryCondition,
};

mod defenses;

use super::{battle_ages, Card, Deployment, Expedition, Neutral, Route, Target, MAX_STRENGTH};
use crate::{
    rng::SplitMix, systems, EntityIdGenerator, GameData, PlayerModifiers, SavedMatch, SimRuntime,
    SimWorld, WorldMap,
};

const HOLD_SECONDS: u64 = 240;
// Leave room for workers even in the first age.
const MAX_TROOPS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Objective {
    Capital,
    Settle,
    Hold,
}

#[derive(Resource, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Encounter {
    pub setup: SkirmishSetup,
    pub seed: u64,
    pub token: u64,
    pub start_age: u8,
    pub final_age: u8,
    pub objective: Objective,
    pub defending: bool,
    pub human_troops: u32,
    pub rival_troops: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplies: Option<[shared::ResourceBundle; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment: Option<Deployment>,
}

impl Encounter {
    /// Strength already includes the armies supporting each side and the
    /// province's defenses. Each additional point deploys one more soldier.
    #[allow(clippy::too_many_arguments)]
    pub fn plan(
        expedition: &Expedition,
        seed: u64,
        token: u64,
        completed_turns: u32,
        defending: bool,
        attack_strength: u32,
        defense_strength: u32,
        ruler: &Ruler,
        difficulty: AiDifficulty,
    ) -> Result<Self, String> {
        let (objective, rival) = match &expedition.target {
            Target::Neutral(Neutral::Claim) => return Err("A free claim has no battle.".into()),
            Target::Neutral(_) if defending => {
                return Err("A neutral province has no ruler.".into())
            }
            Target::Neutral(Neutral::Settle) => (Objective::Settle, None),
            Target::Neutral(Neutral::Hold) => (Objective::Hold, None),
            Target::Neutral(Neutral::Stronghold) => (Objective::Capital, None),
            Target::Rival { owner, .. } => {
                if defending && &ruler.empire != owner {
                    return Err("The defender does not hold this province.".into());
                }
                let opponent = if defending {
                    &expedition.attacker
                } else {
                    owner
                };
                (Objective::Capital, Some(opponent))
            }
        };
        if !defending && ruler.empire != expedition.attacker {
            return Err("This army belongs to another empire.".into());
        }
        // A map preview can ask for this every frame. Decode the embedded
        // definitions once, only for someone opening the campaign.
        static DATA: std::sync::LazyLock<GameData> = std::sync::LazyLock::new(GameData::embedded);
        let data = &*DATA;
        let (start, end) = battle_ages(&data.tech_tree, completed_turns);
        let mut setup = SkirmishSetup::against_ai(1, difficulty);
        setup.rules.start_age = start.order as u8;
        setup.rules.final_age = end.order as u8;
        (setup.map, setup.opening) = battlefield(expedition, objective);
        setup.rulers.push(Some(ruler.clone()));
        if let Some(empire) = rival {
            let leaders = data.empires.get_leaders_for_empire(empire);
            if leaders.is_empty() {
                return Err("Unknown opposing empire.".into());
            }
            let leader = leaders[SplitMix(seed).below(leaders.len())];
            setup.rulers.push(Some(Ruler {
                empire: empire.clone(),
                leader: leader.id.clone(),
            }));
        } else {
            // A neutral garrison borrows a distinct empire's units and art.
            setup.rulers = crate::rulers_of(&setup, seed, &data.empires);
        }
        let attackers = attack_strength.saturating_add(2).min(MAX_TROOPS);
        let reserve = match objective {
            Objective::Hold => match difficulty {
                AiDifficulty::Hard => 10,
                AiDifficulty::Medium => 8,
                _ => 6,
            },
            Objective::Settle => 0,
            Objective::Capital => 2,
        };
        let defenders = defense_strength.saturating_add(reserve).min(MAX_TROOPS);
        let (human_troops, rival_troops) = if defending {
            (defenders, attackers)
        } else {
            (attackers, defenders)
        };
        let encounter = Self {
            start_age: setup.rules.start_age,
            final_age: setup.rules.final_age,
            setup,
            seed,
            token,
            objective,
            defending,
            human_troops,
            rival_troops,
            card: None,
            supplies: None,
            deployment: None,
        };
        encounter.validate(data)?;
        Ok(encounter)
    }

    /// Apply only to a fresh plan. Resume compares this plan with the saved
    /// encounter and restores the units and resources already on the field.
    pub fn with_card(mut self, card: Option<Card>) -> Result<Self, String> {
        if self.card.is_some() {
            return Err("This card cannot be used here.".into());
        }
        if card == Some(Card::Reinforcements) {
            self.human_troops += Card::EXTRA_TROOPS;
        }
        self.card = card;
        Ok(self)
    }

    /// Seat one belongs to the campaign player on both attack and defense.
    pub fn supplies_for(&self, player: PlayerId) -> Option<&shared::ResourceBundle> {
        let rates = self.supplies.as_ref()?;
        match player {
            PlayerId::PLAYER_1 => Some(&rates[0]),
            PlayerId::PLAYER_2 => Some(&rates[1]),
            _ => None,
        }
    }

    pub fn objective_text(&self) -> &'static str {
        match self.objective {
            Objective::Settle => "Build a second city. Town Charters and supplies are ready.",
            Objective::Hold => "Hold your capital for four minutes against two raids.",
            Objective::Capital => "Capture and hold the enemy capital until it assimilates.",
        }
    }

    pub fn hold_ticks_left(&self, tick: u64, tick_rate: u32) -> Option<u64> {
        (self.objective == Objective::Hold)
            .then(|| (HOLD_SECONDS * u64::from(tick_rate)).saturating_sub(tick))
    }

    /// The first snapshot includes the troops and discoveries of the world
    /// age. Restoring a save never goes through this deployment a second time.
    pub fn start(&self, tick_rate: u32) -> Result<SimRuntime, String> {
        if tick_rate == 0 {
            return Err("A battle needs a positive tick rate.".into());
        }
        let (mut runtime, bases) = SimRuntime::start_match(tick_rate, self.seed, &self.setup);
        let world = runtime.app.world_mut();
        self.validate(world.resource::<GameData>())?;
        world.insert_resource(self.clone());
        if self.objective == Objective::Settle {
            world
                .run_system_once(settlement_supplies)
                .map_err(|e| e.to_string())?;
        }
        if self.deployment.is_some() {
            world
                .run_system_once(defenses::place)
                .map_err(|e| e.to_string())??;
        }
        world
            .run_system_once(systems::obstacle_system)
            .map_err(|e| e.to_string())?;
        if let Some(card) = self.card {
            let mut state = world.resource_mut::<SimWorld>();
            let stock = &mut state.get_player_mut(PlayerId::PLAYER_1).unwrap().resources;
            match card {
                Card::Provisions => {
                    stock.food += 150;
                    stock.wood += 150;
                }
                Card::Engineers => stock.stone += 150,
                Card::Fleet if self.setup.opening != Opening::Waterside => stock.gold += 100,
                _ => {}
            }
        }
        let rival = world.run_system_once(deploy).map_err(|e| e.to_string())??;
        if self.objective == Objective::Hold {
            world
                .resource_mut::<systems::AiPlayers>()
                .scripted_until(PlayerId::PLAYER_2, HOLD_SECONDS * u64::from(tick_rate));
            // The two waves have real units and normal combat orders. The
            // command buffer preserves the second wave across mid-raid saves.
            let (first, second) = rival.split_at(rival.len() / 2);
            for (delay, soldiers) in [(10, first), (110, second)] {
                runtime.enqueue_for_next_tick(
                    PlayerId::PLAYER_2,
                    delay * u64::from(tick_rate),
                    vec![GameCommand::AttackMove {
                        entities: soldiers.to_vec(),
                        target_x: bases[0].start.0,
                        target_z: bases[0].start.1,
                    }],
                );
            }
        }
        runtime.compute_borders();
        runtime.capture_snapshot();
        Ok(runtime)
    }

    fn validate(&self, data: &GameData) -> Result<(), String> {
        let [Some(human), Some(rival)] = self.setup.rulers.as_slice() else {
            return Err("A campaign battle needs two rulers.".into());
        };
        let age = data
            .tech_tree
            .ages
            .iter()
            .find(|a| a.order == u32::from(self.start_age))
            .ok_or("Unknown campaign age.")?;
        let end = data.tech_tree.next_age(&age.id).unwrap_or(age);
        let rules = MatchRules {
            start_age: self.start_age,
            final_age: self.final_age,
            ..Default::default()
        };
        if let Some(plan) = &self.deployment {
            let mut seen = std::collections::BTreeSet::new();
            if plan.strength > MAX_STRENGTH
                || (self.objective != Objective::Capital
                    && (plan.strength != 0 || !plan.wonders[1].is_empty()))
                || plan.wonders.iter().flatten().any(|w| !seen.insert(w))
            {
                return Err("Invalid provincial deployment.".into());
            }
        }
        if self.setup.rules != rules
            || self.setup.extra_humans != 0
            || self.setup.ai_opponents != 1
            || self.setup.victory != VictoryCondition::Capital
            || !AiDifficulty::ALL.contains(&self.setup.difficulty)
            || !data.empires.is_ruler(human)
            || !data.empires.is_ruler(rival)
            || human.empire == rival.empire
            || self.defending && self.objective != Objective::Capital
            || end.order != u32::from(self.final_age)
            || self.supplies.is_some_and(|rates| {
                rates.iter().any(|rate| {
                    rate.oil != 0
                        || shared::ResourceType::ALL
                            .into_iter()
                            .any(|kind| rate.get(kind) > 380)
                })
            })
            || !(1..=MAX_TROOPS
                + Card::EXTRA_TROOPS * u32::from(self.card == Some(Card::Reinforcements)))
                .contains(&self.human_troops)
            || !(1..=MAX_TROOPS).contains(&self.rival_troops)
        {
            return Err("Invalid expedition setup.".into());
        }
        Ok(())
    }

    pub(crate) fn validate_save(&self, saved: &SavedMatch, data: &GameData) -> Result<(), String> {
        self.validate(data)?;
        if saved.seed != self.seed || saved.setup != self.setup || saved.players.len() != 2 {
            return Err("This checkpoint belongs to a different expedition.".into());
        }
        for (seat, ruler) in self.setup.rulers.iter().enumerate() {
            let player = saved
                .players
                .iter()
                .find(|p| usize::from(p.id.0) == seat + 1)
                .ok_or("Missing campaign player.")?;
            if &player.ruler != ruler
                || !data
                    .tech_tree
                    .get_age(&player.current_age.0)
                    .is_some_and(|age| {
                        (u32::from(self.start_age)..=u32::from(self.final_age)).contains(&age.order)
                    })
            {
                return Err("This ruler or age does not belong to the expedition.".into());
            }
        }
        Ok(())
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u64(self.seed);
        h.u64(self.token);
        h.u8(self.start_age);
        h.u8(self.final_age);
        h.u8(self.objective as u8);
        h.bool(self.defending);
        h.u32(self.human_troops);
        h.u32(self.rival_troops);
        if let Some(card) = self.card {
            h.u8(card as u8);
        }
        if let Some(plan) = &self.deployment {
            h.u8(plan.strength);
            for seat in &plan.wonders {
                h.u8(seat.len() as u8);
                for wonder in seat {
                    h.u8(*wonder as u8);
                }
            }
        }
        if let Some(rates) = self.supplies {
            for rate in rates {
                for kind in shared::ResourceType::ALL {
                    h.u32(rate.get(kind));
                }
            }
        }
    }
}

impl SimRuntime {
    pub fn encounter(&self) -> Option<&Encounter> {
        self.app.world().get_resource()
    }
}

fn battlefield(expedition: &Expedition, objective: Objective) -> (MapKind, Opening) {
    use MapKind::*;
    use Opening::*;
    match (expedition.route, expedition.to.as_str()) {
        // A raid fights on one shore even when the expedition came by sea.
        (Route::Sea, _) if objective == Objective::Hold => (TwinBays, Waterside),
        (Route::Sea, "japan" | "britain" | "indies" | "caribbean") => (Islands, Waterside),
        (Route::Sea, "maghreb" | "nile" | "australasia" | "italy" | "iberia") => {
            (NorthSouth, Waterside)
        }
        (Route::Sea, _) => (EastWest, Waterside),
        (Route::Land, "rhine" | "danube" | "nile" | "amazon" | "congo" | "india") => {
            (Riverlands, Inland)
        }
        (Route::Land, "maghreb" | "italy" | "anatolia" | "balkans") => (InlandSea, Inland),
        (Route::Land, _) => (TwinBays, Inland),
    }
}

// The match setup has already granted earlier discoveries to both sides.
fn settlement_supplies(
    data: Res<GameData>,
    mut world: ResMut<SimWorld>,
    mut modifiers: ResMut<PlayerModifiers>,
) {
    let state = world
        .get_player_mut(PlayerId::PLAYER_1)
        .expect("campaign player");
    systems::complete_research(state, "civic_1", &data, &mut modifiers);
    if let Some(city) = data.building_defs.for_type(BuildingType::TownCenter) {
        state.resources.wood = state.resources.wood.max(city.cost.wood);
        state.resources.stone = state.resources.stone.max(city.cost.stone);
    }
}

// The garrison occupies real, unblocked tiles. In Hold the local forces
// muster outside the player's borders, on the same bank of any river.
#[allow(clippy::too_many_arguments)]
fn deploy(
    mut commands: Commands,
    encounter: Res<Encounter>,
    data: Res<GameData>,
    map: Res<WorldMap>,
    obstacles: Res<systems::Obstacles>,
    mut world: ResMut<SimWorld>,
    mut ids: ResMut<EntityIdGenerator>,
    modifiers: Res<PlayerModifiers>,
) -> Result<Vec<EntityId>, String> {
    let mut rival = Vec::new();
    let city = data
        .building_defs
        .for_type(BuildingType::TownCenter)
        .ok_or("Missing city.")?;
    for (seat, count) in [encounter.human_troops, encounter.rival_troops]
        .into_iter()
        .enumerate()
    {
        let player = PlayerId(seat as u8 + 1);
        let mut extras = Vec::new();
        if let Some(plan) = &encounter.deployment {
            let stock = &mut world.get_player_mut(player).unwrap().resources;
            for &wonder in &plan.wonders[seat] {
                wonder.grant(stock);
                if let Some(kind) = wonder.unit() {
                    extras.push(kind);
                }
            }
        }
        let raiding = seat == 1 && encounter.objective == Objective::Hold;
        let spots = if raiding {
            raid_camp(&map.0, &obstacles, count as usize)?
        } else {
            systems::garrison_exits(
                &map.0,
                &obstacles,
                map.0.starts()[seat],
                city.footprint,
                count as usize + extras.len(),
            )
        };
        // Garrison half the defending force with archers. A marching
        // army needs more infantry to take a city.
        let garrison = (seat == 0) == encounter.defending && !raiding;
        let ranged_every = if garrison { 2 } else { 3 };
        for (index, (x, z)) in spots.into_iter().enumerate() {
            let kind = if index >= count as usize {
                extras[index - count as usize]
            } else if index % ranged_every == 1 {
                UnitType::Archer
            } else {
                UnitType::Infantry
            };
            let mut deployed = None;
            systems::grant_units(
                &mut commands,
                &mut world,
                &mut ids,
                &data,
                &modifiers,
                player,
                kind,
                [(x, z)],
                |id| deployed = Some(id),
            );
            let id = deployed.ok_or("Missing campaign unit.")?;
            if seat == 1 {
                rival.push(id);
            }
        }
    }
    if encounter.card == Some(Card::Fleet) && encounter.setup.opening == Opening::Waterside {
        let at = anchorage(&map.0, &obstacles).ok_or("No open water for the naval escort.")?;
        let mut ship = None;
        systems::grant_units(
            &mut commands,
            &mut world,
            &mut ids,
            &data,
            &modifiers,
            PlayerId::PLAYER_1,
            UnitType::Warship,
            [at],
            |id| ship = Some(id),
        );
        ship.ok_or("Missing escort ship.")?;
    }
    Ok(rival)
}

// Prefer a navigable berth off the starting coast, clear of obstacles and
// with water on all four sides. Never put the escort on an inland pond.
fn anchorage(map: &shared::GameMap, obstacles: &systems::Obstacles) -> Option<(f32, f32)> {
    let waters = map.water_regions();
    let (cx, cz) = map.starts()[0];
    let half = map.half();
    (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x as f32, z as f32)))
        .filter(|&(x, z)| {
            waters.at(x, z).is_some() && obstacles.building_at(systems::cell_of(x, z)).is_none()
        })
        .min_by_key(|&(x, z)| {
            let open = [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)]
                .iter()
                .all(|(dx, dz)| waters.at(x + dx, z + dz).is_some());
            (!open, ((x - cx).powi(2) + (z - cz).powi(2)) as u32)
        })
}

fn raid_camp(
    map: &shared::GameMap,
    obstacles: &systems::Obstacles,
    count: usize,
) -> Result<Vec<(f32, f32)>, String> {
    let (cx, cz) = map.starts()[0];
    let land = map.land_regions();
    let home = land.at(cx, cz).ok_or("The outpost is not on land.")?;
    let mut spots = Vec::with_capacity(count);
    // Try the four approaches, moving closer only on a narrow peninsula.
    // Prefer a compact group with an unobstructed march to the town.
    for distance in (10..=46).rev().step_by(4) {
        for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let along = |step| (cx + (step * dx) as f32, cz + (step * dz) as f32);
            // A winding inlet can make two points on the same continent
            // a long detour apart. Keep the march short even there.
            if !(1..=distance).all(|step| {
                let (x, z) = along(step);
                land.at(x, z) == Some(home)
            }) {
                continue;
            }
            let (x, z) = along(distance);
            spots.clear();
            for i in 0..25 {
                let (x, z) = (x + (i % 5 - 2) as f32, z + (i / 5 - 2) as f32);
                if land.at(x, z) == Some(home)
                    && obstacles.building_at(systems::cell_of(x, z)).is_none()
                {
                    spots.push((x, z));
                    if spots.len() == count {
                        return Ok(spots);
                    }
                }
            }
        }
    }
    Err("No dry ground for the raiders.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::{Board, Position, Starts};
    use crate::{Health, LastHit, ProductionItem, ProductionQueue, TickScheduler};
    use shared::{AgeId, EntityType, PlayerStatus, ResourceBundle, TechId, WorldSnapshot};

    const ME: PlayerId = PlayerId::PLAYER_1;
    const THEM: PlayerId = PlayerId::PLAYER_2;

    fn plan(from: &str, to: &str, turns: u32, defending: bool) -> Encounter {
        let data = crate::load_empire_data();
        let board = Board::world(&data).unwrap();
        let position = Position::new(&board, Starts::Historical, 0);
        let attack = position.preview(&board, from, to).unwrap();
        let empire = position.owner(if defending { to } else { from }).unwrap();
        let ruler = Ruler {
            empire: empire.clone(),
            leader: data.get_leaders_for_empire(empire)[0].id.clone(),
        };
        let defense = match attack.target {
            Target::Neutral(Neutral::Settle) => 1,
            Target::Neutral(Neutral::Hold) => 2,
            Target::Neutral(Neutral::Stronghold) => 3,
            _ => 5,
        };
        Encounter::plan(
            &attack,
            4242,
            73,
            turns,
            defending,
            2,
            defense,
            &ruler,
            AiDifficulty::Medium,
        )
        .unwrap()
    }

    fn snapshot(runtime: &SimRuntime) -> &WorldSnapshot {
        runtime.get_snapshot().unwrap()
    }

    fn step_to(runtime: &mut SimRuntime, tick: u64) {
        runtime
            .world_mut()
            .resource_mut::<TickScheduler>()
            .current_tick = tick - 1;
        runtime.step();
    }

    fn build(runtime: &mut SimRuntime, kind: BuildingType) -> EntityId {
        let (x, z) = runtime.map().starts()[0];
        let builders: Vec<_> = snapshot(runtime)
            .entities
            .iter()
            .filter(|e| e.owner == Some(ME) && e.citizen.is_some())
            .map(|e| e.id)
            .collect();
        // Try the open ground on each side of the capital, just as a
        // player would. The foundation must be affordable on the first tick.
        for (dx, dz) in [(0, 8), (8, 0), (0, -8), (-8, 0)] {
            runtime.enqueue_for_next_tick(
                ME,
                0,
                vec![GameCommand::Build {
                    builders: builders.clone(),
                    building_type: kind,
                    grid_x: shared::tile_grid_step(x as i32 + dx),
                    grid_z: shared::tile_grid_step(z as i32 + dz),
                }],
            );
            runtime.step();
            let Some(site) = snapshot(runtime)
                .entities
                .iter()
                .find(|e| {
                    e.owner == Some(ME)
                        && e.entity_type == EntityType::Building(kind)
                        && e.construction.is_some()
                })
                .map(|e| e.id)
            else {
                continue;
            };
            assert_eq!(snapshot(runtime).players[0].status, PlayerStatus::Playing);
            for _ in 0..600 {
                runtime.step();
                if snapshot(runtime)
                    .entities
                    .iter()
                    .any(|e| e.id == site && e.construction.is_none())
                {
                    return site;
                }
                assert_eq!(snapshot(runtime).players[0].status, PlayerStatus::Playing);
            }
            panic!("builders did not finish {kind:?}");
        }
        panic!("no {kind:?} foundation");
    }

    #[test]
    fn the_defender_alone_gets_the_provincial_town_on_both_coasts_and_inland() {
        use BuildingType::*;
        for (to, turns, defending) in [
            ("gaul", 0, false),
            ("balkans", 3, true),
            ("gaul", 6, true),
            ("balkans", 9, false),
        ] {
            let mut battle = plan("italy", to, turns, defending);
            battle.deployment = Some(Deployment {
                strength: 6,
                wonders: Default::default(),
            });
            let mut live = battle.start(20).unwrap();
            let defender = if defending { ME } else { THEM };
            let expected = crate::conquest::defenses(6, battle.start_age).collect::<Vec<_>>();
            assert_eq!(
                expected.len(),
                if turns == 0 {
                    3
                } else if turns == 3 {
                    4
                } else {
                    5
                }
            );
            let mut actual = Vec::new();
            for b in &snapshot(&live).entities {
                if let EntityType::Building(kind) = b.entity_type {
                    if kind == TownCenter {
                        continue;
                    }
                    assert_eq!(b.owner, Some(defender));
                    assert!(b.construction.is_none());
                    actual.push(kind);
                    let (x, z) = (b.position[0], b.position[2]);
                    assert!(live.map().is_land(x, z));
                    let size = live.building_def(kind).unwrap().footprint;
                    for e in &snapshot(&live).entities {
                        if e.id == b.id {
                            continue;
                        }
                        let other = match e.entity_type {
                            EntityType::Building(k) => live.building_def(k).unwrap().footprint,
                            _ => 1,
                        };
                        assert!(!shared::squares_overlap(
                            x,
                            z,
                            size,
                            e.position[0],
                            e.position[2],
                            other
                        ));
                    }
                }
            }
            assert_eq!(actual, expected);
            live.step();
            let mut loaded = SimRuntime::restore(&live.save().unwrap()).unwrap();
            live.step();
            loaded.step();
            assert_eq!(
                snapshot(&live).compute_hash(),
                snapshot(&loaded).compute_hash()
            );
        }
    }

    #[test]
    fn wonders_stack_with_cards_and_are_not_reissued_on_load() {
        use crate::conquest::Landmark::*;
        let mut battle = plan("italy", "gaul", 0, true)
            .with_card(Some(Card::Provisions))
            .unwrap();
        let control = battle.start(20).unwrap();
        battle.deployment = Some(Deployment {
            strength: 1,
            wonders: [
                vec![Angkor, Nalanda, Pharos, Carthage, MachuPicchu],
                vec![Persepolis, Orkhon, Zimbabwe, ChichenItza],
            ],
        });
        let mut live = battle.start(20).unwrap();
        let stock = |game: &SimRuntime, seat: usize| snapshot(game).players[seat].resources;
        assert_eq!(
            stock(&live, 0),
            stock(&control, 0)
                + ResourceBundle {
                    knowledge: 50,
                    food: 100,
                    wood: 100,
                    ..Default::default()
                }
        );
        assert_eq!(
            stock(&live, 1),
            stock(&control, 1)
                + ResourceBundle {
                    gold: 100,
                    stone: 100,
                    ..Default::default()
                }
        );
        for (player, kind) in [
            (ME, UnitType::Citizen),
            (ME, UnitType::Scout),
            (THEM, UnitType::Archer),
            (THEM, UnitType::Cavalry),
        ] {
            let count = |game: &SimRuntime| {
                snapshot(game)
                    .entities
                    .iter()
                    .filter(|e| e.owner == Some(player) && e.entity_type == EntityType::Unit(kind))
                    .count()
            };
            assert_eq!(count(&live), count(&control) + 1);
        }
        live.step();
        let loaded = SimRuntime::restore(&live.save().unwrap()).unwrap();
        assert_eq!(snapshot(&live).players, snapshot(&loaded).players);
        assert_eq!(
            snapshot(&live).entities.len(),
            snapshot(&loaded).entities.len()
        );
        let plan = battle.deployment.as_mut().unwrap();
        plan.wonders[1].push(Nalanda);
        assert!(battle.start(20).is_err());
        battle.deployment.as_mut().unwrap().strength = 7;
        battle.deployment.as_mut().unwrap().wonders[1].pop();
        assert!(battle.start(20).is_err());
    }

    #[test]
    fn tactical_cards_only_deploy_for_the_player_and_restoring_does_not_repeat_them() {
        for defending in [false, true] {
            let battle = plan("italy", "balkans", 0, defending);
            let baseline = battle.start(20).unwrap();
            for card in Card::ALL {
                let boosted = battle.clone().with_card(Some(card)).unwrap();
                assert!(boosted.clone().with_card(Some(card)).is_err());
                let mut game = boosted.start(20).unwrap();
                let view = snapshot(&game);
                let me = &view.players[0];
                let start = &snapshot(&baseline).players[0];
                let extra = if card == Card::Provisions { 150 } else { 0 };
                assert_eq!(me.resources.food, start.resources.food + extra);
                assert_eq!(me.resources.wood, start.resources.wood + extra);
                assert_eq!(
                    me.resources.stone,
                    start.resources.stone + 150 * u32::from(card == Card::Engineers)
                );
                assert_eq!(view.players[1], snapshot(&baseline).players[1]);
                assert_eq!(
                    me.population,
                    start.population
                        + match card {
                            Card::Reinforcements => 2,
                            Card::Fleet => game.unit_def(UnitType::Warship).unwrap().population,
                            _ => 0,
                        }
                );
                if card == Card::Fleet {
                    let ship = view
                        .entities
                        .iter()
                        .find(|e| {
                            e.owner == Some(ME)
                                && e.entity_type == EntityType::Unit(UnitType::Warship)
                        })
                        .unwrap();
                    assert!(game
                        .map()
                        .water_regions()
                        .at(ship.position[0], ship.position[2])
                        .is_some());
                }
                game.step();
                let saved = game.save().unwrap();
                let restored = SimRuntime::restore(&saved).unwrap();
                assert_eq!(restored.encounter(), Some(&boosted));
                assert_eq!(snapshot(&restored).players, snapshot(&game).players);
            }
        }
        let land = plan("italy", "gaul", 0, false);
        let normal = land.start(20).unwrap();
        let convoy = land
            .with_card(Some(Card::Fleet))
            .unwrap()
            .start(20)
            .unwrap();
        let me = &snapshot(&convoy).players[0];
        let base = &snapshot(&normal).players[0];
        assert_eq!(me.resources.gold, base.resources.gold + 100);
        assert_eq!(me.population, base.population);
    }

    #[test]
    fn holdings_pay_both_seats_across_a_mid_minute_checkpoint() {
        // The scripted opponent in this objective never spends the test income.
        let mut battle = plan("italy", "rhine", 0, false);
        let mut plain = battle.start(10).unwrap();
        let rates = [
            ResourceBundle {
                food: 10,
                stone: 8,
                knowledge: 4,
                ..Default::default()
            },
            ResourceBundle {
                wood: 10,
                gold: 6,
                ..Default::default()
            },
        ];
        battle.supplies = Some(rates);
        let mut live = battle.start(10).unwrap();
        assert_ne!(
            snapshot(&plain).compute_hash(),
            snapshot(&live).compute_hash()
        );
        for _ in 0..247 {
            live.step();
            plain.step();
        }
        let mut saved = SimRuntime::restore(&live.save().unwrap()).unwrap();
        for _ in 247..600 {
            live.step();
            plain.step();
            saved.step();
        }
        assert_eq!(
            snapshot(&live).compute_hash(),
            snapshot(&saved).compute_hash()
        );
        for (i, rate) in rates.into_iter().enumerate() {
            let a = &snapshot(&plain).players[i];
            let b = &snapshot(&live).players[i];
            assert_eq!(b.income, a.income + rate);
            assert_eq!(b.resources, a.resources + rate);
        }
    }

    #[test]
    fn deployment_follows_strength_and_the_local_seat_on_either_side() {
        for defending in [false, true] {
            let battle = plan("italy", "gaul", 0, defending);
            let runtime = battle.start(20).unwrap();
            let view = snapshot(&runtime);
            assert_eq!(view.tick, 0);
            let expected = if defending {
                [("french", 7), ("romans", 4)]
            } else {
                [("romans", 4), ("french", 7)]
            };
            for (player, (empire, soldiers)) in view.players.iter().zip(expected) {
                assert_eq!(player.ruler.as_ref().unwrap().empire.0, empire);
                assert_eq!(player.population, soldiers + 3);
                assert_eq!(
                    view.entities
                        .iter()
                        .filter(|e| e.owner == Some(player.id)
                            && matches!(
                                e.entity_type,
                                EntityType::Unit(UnitType::Archer | UnitType::Infantry)
                            ))
                        .count() as u32,
                    soldiers
                );
            }
        }
        let sea = plan("italy", "maghreb", 0, false);
        assert_eq!(sea.objective, Objective::Capital);
        assert_eq!(sea.setup.opening, Opening::Waterside);
        assert_eq!(sea.rival_troops, 5);
    }

    #[test]
    fn both_players_keep_prior_discoveries_and_may_advance_only_once() {
        for (turns, start, end) in [(0, 1, 2), (6, 3, 4), (15, 6, 7), (27, 8, 8)] {
            let battle = plan("italy", "gaul", turns, false);
            assert_eq!((battle.start_age, battle.final_age), (start, end));
            let mut runtime = battle.start(20).unwrap();
            let tree = runtime.tech_tree();
            for state in &snapshot(&runtime).players {
                assert_eq!(
                    tree.get_age(&state.current_age.0).unwrap().order,
                    u32::from(start)
                );
                for tech in &tree.techs {
                    assert_eq!(
                        state.researched_techs.contains(&tech.id),
                        tree.age_of_tech(tech).order < u32::from(start)
                    );
                }
            }
            assert!(runtime.ai_profile(THEM).unwrap().last_age <= u32::from(end));
            let age = tree
                .ages
                .iter()
                .find(|age| age.order == u32::from(end))
                .unwrap();
            let allowed = AgeId::new(&age.id);
            let beyond = tree.next_age(&age.id).map(|age| AgeId::new(&age.id));
            for id in [ME, THEM] {
                let commands = std::iter::once(allowed.clone())
                    .chain(beyond.clone())
                    .map(|age| GameCommand::ReachAge { age })
                    .collect();
                runtime.enqueue_for_next_tick(id, 0, commands);
            }
            runtime.step();
            assert!(snapshot(&runtime)
                .players
                .iter()
                .all(|p| p.current_age == allowed));
        }
    }

    #[test]
    fn an_information_age_checkpoint_keeps_modern_signatures_and_leaves_projects_to_earn() {
        for defending in [false, true] {
            let battle = plan("italy", "gaul", 21, defending);
            let mut game = battle.start(20).unwrap();
            let mut resumed = SimRuntime::restore(&game.save().unwrap()).unwrap();
            for runtime in [&mut game, &mut resumed] {
                let data = runtime.app.world().resource::<GameData>();
                let view = snapshot(runtime);
                for player in &view.players {
                    let empire = &player.ruler.as_ref().unwrap().empire;
                    let signature = &data.unit_defs.signatures(empire)[1];
                    let soldier = view
                        .entities
                        .iter()
                        .find(|e| {
                            e.owner == Some(player.id)
                                && e.entity_type == EntityType::Unit(signature.unit_type)
                        })
                        .unwrap();
                    assert_eq!(soldier.health, Some((signature.hp, signature.hp)));
                    assert!(!data
                        .tech_tree
                        .projects_unlocked(&player.current_age.0, &player.researched_techs));
                }
                runtime.enqueue_for_next_tick(
                    ME,
                    0,
                    vec![GameCommand::ReachAge {
                        age: AgeId::new("information_age"),
                    }],
                );
                runtime.step();
                let player = &snapshot(runtime).players[0];
                assert!(runtime.tech_tree().can_research(
                    "automation",
                    &player.current_age.0,
                    &player.researched_techs
                ));
            }
            assert_eq!(
                snapshot(&game).compute_hash(),
                snapshot(&resumed).compute_hash()
            );
        }
    }

    #[test]
    fn an_over_limit_library_order_is_free_and_an_inherited_queue_cannot_bypass_the_cap() {
        let mut runtime = plan("italy", "gaul", 0, false).start(20).unwrap();
        runtime
            .sim_world_mut()
            .get_player_mut(ME)
            .unwrap()
            .resources = ResourceBundle::splat(5000);
        let library = build(&mut runtime, BuildingType::Library);
        // The developer order completes all the tracks, so the only
        // thing preventing the next age here is the campaign ceiling.
        runtime.enqueue_for_next_tick(
            ME,
            0,
            vec![GameCommand::ReachAge {
                age: AgeId::new("classical_age"),
            }],
        );
        runtime.step();
        let mut saved = runtime.save().unwrap();
        let saved_library = saved
            .entities
            .iter_mut()
            .find(|e| e.id == library.0)
            .unwrap();
        for id in ["medieval_age", "military_3"] {
            let item = ProductionItem::research(id, ResourceBundle::ZERO, 1);
            assert!(saved_library.queue.as_mut().unwrap().queue(item));
        }
        let mut runtime = SimRuntime::restore(&saved).unwrap();
        runtime.step();
        runtime.step();
        assert_eq!(snapshot(&runtime).players[0].current_age.0, "classical_age");
        assert!(!snapshot(&runtime).players[0]
            .researched_techs
            .iter()
            .any(|id| id == "military_3"));
        let before = snapshot(&runtime).players[0].resources;
        runtime.enqueue_for_next_tick(
            ME,
            0,
            vec![GameCommand::ResearchTech {
                building: library,
                tech_id: TechId::new("medieval_age"),
            }],
        );
        runtime.step();
        assert_eq!(snapshot(&runtime).players[0].resources, before);
        let world = runtime.world_mut();
        let entity = world
            .resource::<SimWorld>()
            .get_bevy_entity(library)
            .unwrap();
        assert!(world
            .get::<ProductionQueue>(entity)
            .unwrap()
            .items
            .is_empty());
    }

    #[test]
    fn settle_wins_as_the_second_city_finishes_and_not_as_it_is_laid() {
        let battle = plan("russia", "siberia", 0, false);
        assert_eq!(battle.objective, Objective::Settle);
        let mut runtime = battle.start(20).unwrap();
        build(&mut runtime, BuildingType::TownCenter);
        assert_eq!(snapshot(&runtime).players[0].status, PlayerStatus::Won);
        assert_eq!(snapshot(&runtime).players[1].status, PlayerStatus::Defeated);
    }

    #[test]
    fn hold_issues_two_raids_survives_reload_and_wins_at_the_deadline() {
        let battle = plan("italy", "rhine", 0, false);
        let mut runtime = battle.start(20).unwrap();
        let first = runtime.save().unwrap();
        assert_eq!(first.commands.len(), 2);
        let arrival = first.commands[0].tick;
        let reserve = first.commands[1].tick;
        assert!(arrival < reserve && reserve < HOLD_SECONDS * 20);
        let raiders = |snapshot: &WorldSnapshot| -> Vec<_> {
            snapshot
                .entities
                .iter()
                .filter(|e| {
                    e.owner == Some(THEM)
                        && matches!(
                            e.entity_type,
                            EntityType::Unit(UnitType::Infantry | UnitType::Archer)
                        )
                })
                .map(|e| e.position)
                .collect()
        };
        let deployed = raiders(snapshot(&runtime));
        assert_eq!(deployed.len() as u32, battle.rival_troops);
        step_to(&mut runtime, arrival);
        for _ in 0..20 {
            runtime.step();
        }
        let now = raiders(snapshot(&runtime));
        let half = deployed.len() / 2;
        assert_ne!(&deployed[..half], &now[..half]);
        let saved = runtime.save().unwrap();
        assert_eq!(saved.commands.len(), 1);
        assert_eq!(
            saved
                .entities
                .iter()
                .filter(|e| e
                    .owner
                    .as_ref()
                    .is_some_and(|owner| owner.player_id == THEM)
                    && e.combatant.as_ref().is_some_and(|soldier| matches!(
                        soldier.order,
                        crate::CombatOrder::AttackMove { .. }
                    )))
                .count(),
            half
        );
        let text = ron::ser::to_string(&saved).unwrap();
        let mut resumed = SimRuntime::restore(&ron::from_str(&text).unwrap()).unwrap();
        assert_eq!(resumed.encounter(), Some(&battle));
        assert_eq!(
            snapshot(&runtime).compute_hash(),
            snapshot(&resumed).compute_hash()
        );
        for game in [&mut runtime, &mut resumed] {
            step_to(game, reserve);
            for _ in 0..20 {
                game.step();
            }
            assert_ne!(&now[half..], &raiders(snapshot(game))[half..]);
            step_to(game, HOLD_SECONDS * 20 - 1);
            assert_eq!(snapshot(game).players[0].status, PlayerStatus::Playing);
            game.step();
            assert_eq!(snapshot(game).players[0].status, PlayerStatus::Won);
        }
        assert_eq!(
            snapshot(&runtime).compute_hash(),
            snapshot(&resumed).compute_hash()
        );
    }

    #[test]
    fn the_final_missile_preempts_a_hold_victory_even_across_a_checkpoint() {
        let battle = plan("italy", "rhine", 21, false);
        let mut game = battle.start(20).unwrap();
        let deadline = HOLD_SECONDS * 20;
        {
            let mut world = game.sim_world_mut();
            world.missiles.fired = shared::launch_limit(2) as u8;
            world.missiles.strikes.push(shared::Strike {
                owner: ME,
                silo: EntityId(9999),
                impact: deadline + 1,
                target: (0, 0),
            });
        }
        step_to(&mut game, deadline);
        assert!(snapshot(&game)
            .players
            .iter()
            .all(|p| p.status == PlayerStatus::Playing));
        let mut resumed = SimRuntime::restore(&game.save().unwrap()).unwrap();
        for runtime in [&mut game, &mut resumed] {
            runtime.step();
            assert!(snapshot(runtime)
                .players
                .iter()
                .all(|p| p.status == PlayerStatus::Draw));
            assert!(snapshot(runtime).drawn());
        }
        assert_eq!(
            snapshot(&game).compute_hash(),
            snapshot(&resumed).compute_hash()
        );
    }

    #[test]
    fn the_deadline_does_not_save_a_captured_capital_or_a_resignation() {
        let battle = plan("japan", "indies", 0, false);
        let mut runtime = battle.start(20).unwrap();
        let capital = snapshot(&runtime).players[0].capital.unwrap();
        let world = runtime.world_mut();
        let entity = world
            .resource::<SimWorld>()
            .get_bevy_entity(capital)
            .unwrap();
        world.get_mut::<Health>(entity).unwrap().current = 0;
        world.entity_mut(entity).insert(LastHit(THEM));
        step_to(&mut runtime, HOLD_SECONDS * 20);
        assert_eq!(snapshot(&runtime).players[0].status, PlayerStatus::Playing);
        runtime.enqueue_for_next_tick(ME, 0, vec![GameCommand::Resign]);
        runtime.step();
        assert_eq!(snapshot(&runtime).players[0].status, PlayerStatus::Defeated);
        assert_eq!(snapshot(&runtime).players[1].status, PlayerStatus::Won);
    }

    #[test]
    fn raiders_can_reach_the_outpost_on_river_and_coastal_maps() {
        for (from, to) in [("italy", "rhine"), ("japan", "indies")] {
            let battle = plan(from, to, 0, false);
            let mut runtime = battle.start(20).unwrap();
            // Leave all the defenders where they spawned. A real raid
            // should make contact long before the second wave marches.
            let fought = (0..20 * 60).any(|_| {
                runtime.step();
                snapshot(&runtime).entities.iter().any(|entity| {
                    entity.owner == Some(THEM)
                        && entity
                            .combat
                            .as_ref()
                            .is_some_and(|fight| fight.strikes > 0)
                })
            });
            assert!(fought, "no soldier reached {to}");
        }
    }

    #[test]
    fn strongholds_and_defenses_use_normal_capital_assimilation() {
        for (target, defending) in [("maghreb", false), ("gaul", true)] {
            let battle = plan("italy", target, 3, defending);
            assert_eq!(battle.objective, Objective::Capital);
            let mut runtime = battle.start(20).unwrap();
            let id = snapshot(&runtime).players[1].capital.unwrap();
            let world = runtime.world_mut();
            let entity = world.resource::<SimWorld>().get_bevy_entity(id).unwrap();
            world.get_mut::<Health>(entity).unwrap().current = 0;
            world.entity_mut(entity).insert(LastHit(ME));
            runtime.step();
            assert_eq!(snapshot(&runtime).players[0].status, PlayerStatus::Playing);
            let world = runtime.world_mut();
            world
                .get_mut::<crate::Assimilating>(entity)
                .unwrap()
                .ticks_left = 1;
            runtime.step();
            assert_eq!(snapshot(&runtime).players[0].status, PlayerStatus::Won);
            assert_eq!(snapshot(&runtime).players[1].status, PlayerStatus::Defeated);
        }
    }

    #[test]
    fn saved_ages_and_rulers_are_validated_and_ordinary_skirmishes_stay_ordinary() {
        let battle = plan("italy", "gaul", 6, false);
        let mut runtime = battle.start(20).unwrap();
        let mut save = runtime.save().unwrap();
        save.encounter.as_mut().unwrap().final_age += 1;
        assert!(SimRuntime::restore(&save).is_err());
        save.encounter = Some(battle.clone());
        let ruler = save.players[0].ruler.take();
        assert!(SimRuntime::restore(&save).is_err());
        save.players[0].ruler = ruler;
        save.players[0].current_age = AgeId::new("ancient_age");
        assert!(SimRuntime::restore(&save).is_err());
        let mut regular = SimRuntime::start_match(
            20,
            battle.seed,
            &SkirmishSetup {
                rules: MatchRules::default(),
                ..battle.setup.clone()
            },
        )
        .0;
        assert_eq!(regular.encounter(), None);
        let text = ron::ser::to_string(&regular.save().unwrap()).unwrap();
        assert!(!text.contains("encounter:"));
        let mut resumed = SimRuntime::restore(&ron::from_str(&text).unwrap()).unwrap();
        resumed.enqueue_for_next_tick(
            ME,
            0,
            vec![GameCommand::ReachAge {
                age: AgeId::new("industrial_age"),
            }],
        );
        resumed.step();
        assert_eq!(
            snapshot(&resumed).players[0].current_age.0,
            "industrial_age"
        );
    }
}
