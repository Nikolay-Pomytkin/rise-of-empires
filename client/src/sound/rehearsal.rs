//! A match by ear, for whoever changes the sounds. Computers play it, the real
//! mixer runs on it with no device, and what comes out is counted or written
//! to `target/match`:
//!
//! ```sh
//! cargo test -p client count_a_match -- --ignored --nocapture
//! cargo test -p client record_a_match -- --ignored --nocapture
//! cargo test -p client raid_over_a_battle -- --ignored --nocapture
//! ```
//!
//! The camera goes where a player's would: to a fight of theirs while there is
//! one, else round their buildings. Nobody clicks, so no orders are heard.
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use shared::{
    AiDifficulty, BuildingType, EntityId, EntityType, GameCommand, MapKind, PlayerId,
    SkirmishSetup, StampedCommand,
};

use super::*;
use crate::crops::{FarmStage, SEASON_SECONDS};
use crate::iso::grid_to_screen;

const FRAME: f32 = 1.0 / 30.0;
const RATE: usize = 32000;
/// The match that is played, unless `SEED` names another. This one has woods,
/// a river, a coast, snow, and all sorts of arms.
const SEED: f32 = 25.0;
/// Computers take hours over the ages. Here every player is carried on to the
/// next era at these minutes, so one match is heard from end to end.
const ERAS: [(u64, &str); 3] = [
    (10, "medieval_age"),
    (20, "enlightenment_age"),
    (30, "modern_age"),
];
/// The window, in world pixels at zoom 1.
const VIEW: Vec2 = Vec2::new(1600.0, 900.0);

struct Rehearsal {
    app: App,
    samples: rodio::mixer::MixerSource,
    me: PlayerId,
    /// Where the camera is and where it is going (grid).
    at: Vec2,
    target: Vec2,
    /// Seconds until it may look elsewhere.
    hold: f32,
    zoom: f32,
    fights: usize,
    standing: BTreeMap<EntityId, Vec2>,
    raid: Option<Raid>,
}

/// Nine of the player's squadrons that come over a place, one behind the
/// other, and four guns round it that shoot three of them down. The computers
/// have no aircraft, so all of it is put into the match's snapshots.
struct Raid {
    /// The tick it is on its way from.
    from: u64,
    over: Vec2,
    guns: PlayerId,
}

impl Raid {
    const SQUADRONS: u64 = 9;
    /// How far off the first is as it begins, and each from the next, in
    /// tiles.
    const OFF: f32 = 27.0;
    const APART: f32 = 4.0;
    const SPEED: f32 = 9.0;

    /// Put it into `world`. Whoever has just been shot down, and where.
    fn join(&self, world: &mut shared::WorldSnapshot, me: PlayerId) -> Option<Vec2> {
        use crate::input::sorties::tests::{airfield, squadron};
        // Past any the match has given.
        let id = |n: u64| EntityId((1 << 40) + n);
        let near = |e: &&shared::EntitySnapshot| {
            Vec2::new(e.position[0], e.position[2]).distance_squared(self.over)
        };
        let mark = world.entities.iter().filter(|e| e.owner.is_some());
        let mark = mark.min_by(|a, b| near(a).total_cmp(&near(b)))?.id;
        let step = Self::SPEED / 20.0;
        let flown = (world.tick - self.from) as f32 * step;
        let way = Vec2::from_angle(0.6);
        let mut fallen = None;
        let mut raiders = Vec::new();
        for n in 0..Self::SQUADRONS {
            // Past the place, once it is over 0.
            let past = flown - Self::OFF - Self::APART * n as f32;
            let at = self.over + way * past;
            if n % 3 == 2 && past > 1.0 {
                fallen = fallen.or((past - step <= 1.0).then_some(at));
                continue;
            }
            let mut raider = squadron(0, 0, shared::AirPhase::Raiding);
            raider.id = id(n);
            raider.owner = Some(me);
            raider.position = [at.x, 0.0, at.y];
            let air = raider.air.as_mut().unwrap();
            (air.base, air.heading) = (None, way.into());
            raider.combat = Some(shared::CombatState {
                target: mark,
                in_range: past.abs() < 2.0,
                strikes: u32::from(past >= 0.0),
            });
            raiders.push((past, raider));
        }
        let within = |past: f32| past.abs() < 14.0;
        let nearest = raiders.iter().filter(|(past, _)| within(*past));
        let nearest = nearest.min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        let target = nearest.map(|(_, raider)| raider.id);
        let guns = (0..4u64).map(|n| {
            let mut gun = airfield(0, 0.0);
            gun.id = id(Self::SQUADRONS + n);
            gun.entity_type = EntityType::Building(BuildingType::AntiAirGun);
            gun.owner = Some(self.guns);
            let at = self.over + Vec2::from_angle(n as f32 * 1.6) * 5.0;
            gun.position = [at.x, 0.0, at.y];
            gun.combat = target.map(|target| shared::CombatState {
                target,
                in_range: true,
                // One every half second, none together.
                strikes: ((world.tick + n * 3) / 10) as u32,
            });
            gun
        });
        let guns: Vec<_> = guns.collect();
        world
            .entities
            .extend(raiders.into_iter().map(|(_, raider)| raider));
        world.entities.extend(guns);
        fallen
    }
}

impl Rehearsal {
    fn new(seed: u64, zoom: f32, settings: Settings) -> Self {
        let setup = SkirmishSetup {
            map: MapKind::Riverlands,
            ..SkirmishSetup::against_ai(3, AiDifficulty::Hard)
        };
        let mut session = SimSession::default();
        session.start_skirmish(20, seed, &setup);
        // Player 1 would be a person. This is the match of the computer with
        // the greenest land round its first city, so that woods are heard too.
        let map = session.info.as_ref().unwrap().map();
        let green = |player: PlayerId| {
            let mine = |e: &&shared::EntitySnapshot| e.owner == Some(player);
            let home = session.current.as_ref().unwrap().entities.iter().find(mine);
            let [x, _, z] = home.unwrap().position;
            (-12..=12)
                .flat_map(|dz| (-12..=12).map(move |dx| (x + dx as f32, z + dz as f32)))
                .filter(|&(x, z)| map.is_land(x, z))
                .filter(|&(x, z)| map.biome_at(x, z) == shared::Biome::Temperate)
                .count()
        };
        let me = (2..=setup.player_count()).map(PlayerId);
        let me = me.max_by_key(|&player| green(player)).unwrap();
        session.player = me;
        let runtime = session.runtime.as_mut().unwrap();
        for (i, (minute, age)) in ERAS.into_iter().enumerate() {
            for player in 2..=setup.player_count() {
                let resources = shared::ResourceBundle {
                    gold: 1500,
                    knowledge: 500,
                    oil: 500 * i as u32,
                    ..shared::ResourceBundle::new(1500, 1500, 1500)
                };
                let age = shared::AgeId::new(age);
                let gifts = [
                    GameCommand::GrantResources { resources },
                    GameCommand::ReachAge { age },
                ];
                let at = |(n, gift)| StampedCommand::new(minute * 1200, PlayerId(player), n, gift);
                runtime.enqueue_commands((1u64..).zip(gifts).map(at).collect());
            }
        }
        let half = session.info.as_ref().unwrap().map().half();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            SoundPlugin,
        ))
        .init_asset::<Image>()
        .init_asset::<crate::fog::FogMaterial>()
        .insert_non_send(session)
        .insert_resource(State::new(GameState::InGame))
        .insert_resource(SelectionState {
            active_player: me,
            ..default()
        })
        .insert_resource(FogOfWar::new(half, default(), default()))
        .init_resource::<crate::fog::FogPatches>()
        .insert_resource(settings)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            FRAME,
        )))
        .init_resource::<SettingsMenu>()
        .init_resource::<MatchArtLoading>()
        .init_resource::<BattleNews>()
        .init_resource::<crate::ui::EventLog>()
        .init_resource::<Tips>()
        .init_resource::<FarmStages>()
        .init_resource::<Sunlight>()
        .init_resource::<crate::session::MatchRoster>()
        .init_resource::<crate::cities::CityNames>()
        .init_resource::<crate::presentation::VisualMap>()
        .init_resource::<crate::render::curved_walls::CurvedWallNetwork>()
        .add_systems(
            Update,
            (
                crate::fog::update_fog,
                crate::ui::watch_the_war,
                crate::ui::track_events,
                crate::arrows::loose_arrows,
                crate::arrows::fly_arrows,
            )
                .chain(),
        );
        app.world_mut().spawn((
            MainCamera,
            Transform::default(),
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));
        let (output, samples) = Output::offline();
        app.world_mut().non_send_mut::<Mixer>().output = Some(output);
        Self {
            app,
            samples,
            me,
            at: Vec2::ZERO,
            target: Vec2::ZERO,
            hold: 0.0,
            zoom,
            fights: 0,
            standing: default(),
            raid: None,
        }
    }

    fn session(&self) -> &SimSession {
        self.app.world().non_send::<SimSession>()
    }

    /// Match time.
    fn seconds(&self) -> f32 {
        self.session().tick() as f32 / self.session().tick_rate as f32
    }

    fn era(&self) -> u8 {
        let info = self.session().info.as_ref().unwrap();
        info.era_of(Some(self.me))
    }

    /// Play on unheard. What the player learnt meanwhile is no news after.
    fn skip_to(&mut self, second: f32) {
        let world = self.app.world_mut();
        let session = world.non_send_mut::<SimSession>().into_inner();
        let until = (second * session.tick_rate as f32) as u64;
        let runtime = session.runtime.as_mut().unwrap();
        while runtime.current_tick() < until {
            runtime.step();
        }
        let snapshot = runtime.get_snapshot().cloned().unwrap();
        session.prepared = true;
        session.show(snapshot, true);
        let half = session.info.as_ref().unwrap().map().half();
        world.insert_resource(FogOfWar::new(half, default(), default()));
        world.insert_resource(BattleNews::default());
        world.insert_resource(crate::ui::EventLog::default());
        // The same birds and the same takes, whatever was played before.
        let mixer = world.non_send_mut::<Mixer>().into_inner();
        mixer.quiet();
        mixer.nature = default();
        (mixer.takes, mixer.unheard, mixer.variation) = default();
        self.standing.clear();
        // From so far off that the first look goes straight to its place.
        (self.at, self.target, self.hold) = (Vec2::splat(1000.0), Vec2::splat(1000.0), 0.0);
    }

    /// Choose where to look, as someone running this empire would.
    fn look(&mut self) {
        self.hold -= FRAME;
        let me = self.me;
        let world = self.session().current.as_ref().unwrap();
        let on = |e: &shared::EntitySnapshot| Vec2::new(e.position[0], e.position[2]);
        let mine: HashSet<EntityId> = world
            .entities
            .iter()
            .filter(|e| e.owner == Some(me))
            .map(|e| e.id)
            .collect();
        let fights: Vec<Vec2> = world
            .entities
            .iter()
            .filter(|e| {
                e.combat.is_some_and(|c| {
                    c.in_range && (e.owner == Some(me) || mine.contains(&c.target))
                })
            })
            .map(on)
            .collect();
        let near = |p: Vec2| fights.iter().filter(move |q| p.distance(**q) < 10.0);
        let mut target = self.target;
        let mut hold = self.hold;
        if near(target).next().is_some() {
            target = near(target).sum::<Vec2>() / near(target).count() as f32;
            hold = hold.max(4.0);
        } else if hold <= 0.0 {
            let sites: Vec<Vec2> = world
                .entities
                .iter()
                .filter(|e| e.owner == Some(me) && e.construction.is_none())
                .filter(|e| matches!(e.entity_type, EntityType::Building(kind) if !kind.is_wall()))
                .map(on)
                .collect();
            if let Some(at) = fights.iter().max_by_key(|p| near(**p).count()) {
                (target, hold) = (*at, 8.0);
            } else if !sites.is_empty() {
                // Somewhere else four times a minute, by the match's own
                // clock: a scene played again is the same scene.
                let turn = (self.seconds() / 15.0) as usize;
                target = sites[(turn * 7 + 3) % sites.len()];
            }
        }
        self.fights = fights.len();
        (self.target, self.hold) = (target, hold);
        // A far corner is reached by a click on the map, the rest by panning.
        let step = if self.at.distance(target) > 40.0 {
            1.0
        } else {
            1.0 - (-FRAME / 0.35).exp()
        };
        self.at += (target - self.at) * step;
    }

    /// Show one frame, and add what it sounds like to `out`.
    fn frame(&mut self, out: &mut Vec<f32>) {
        let world = self.app.world_mut();
        let mut session = world.non_send_mut::<SimSession>();
        let shown = session.tick();
        session.advance(FRAME, 5);
        let moved = session.tick() != shown;
        let now = session.current.as_mut().filter(|_| moved);
        let shot_down = self.raid.as_ref().zip(now);
        let shot_down = shot_down.and_then(|(raid, now)| raid.join(now, self.me));
        if let Some(at) = shot_down {
            world.write_message(WorldSound {
                cue: Cue::ShotDown,
                position: grid_to_screen(at.x, at.y),
            });
        }
        self.look();
        let (at, zoom, me) = (self.at, self.zoom, self.me);
        let seconds = self.seconds();
        // Ripe for as much of the year as a farm with most slots worked.
        let mut stages = HashMap::new();
        let mut standing = BTreeMap::new();
        for e in &self.session().current.as_ref().unwrap().entities {
            if let EntityType::Building(kind) = e.entity_type {
                if e.construction.is_none() {
                    standing.insert(e.id, Vec2::new(e.position[0], e.position[2]));
                }
                if kind == BuildingType::Farm {
                    let year = seconds / (1.4 * SEASON_SECONDS) + (e.id.0 % 97) as f32 / 97.0;
                    stages.insert(e.id, FarmStage::at(year).0);
                }
            }
        }
        let fell: Vec<Vec2> = self
            .standing
            .iter()
            .filter(|(id, _)| !standing.contains_key(id))
            .map(|(_, at)| *at)
            .collect();
        self.standing = standing;
        let session = self.session();
        let sun = Sunlight::for_match(
            self.app.world().resource::<Settings>(),
            session.tick(),
            session.tick_rate,
        );
        let world = self.app.world_mut();
        world.insert_resource(sun);
        world.insert_resource(FarmStages(stages));
        for p in fell {
            let fog = world.resource::<FogOfWar>();
            if fog.shows(me, Some(me), p.x, p.y)
                && fog.at(p.x, p.y) == crate::fog::Knowledge::InSight
            {
                world.write_message(WorldSound {
                    cue: Cue::Collapse,
                    position: grid_to_screen(p.x, p.y),
                });
            }
        }
        let mut camera = world.query::<(&mut Transform, &mut Projection)>();
        let (mut transform, mut projection) = camera.single_mut(world).unwrap();
        transform.translation = grid_to_screen(at.x, at.y).extend(0.0);
        if let Projection::Orthographic(lens) = &mut *projection {
            lens.scale = zoom;
            lens.area = Rect::from_center_size(Vec2::ZERO, VIEW * zoom);
        }
        self.app.update();
        // A match runs here much faster than files load: whatever has been
        // asked for is there by the next frame.
        let mixer = self.app.world_mut().non_send_mut::<Mixer>().into_inner();
        for (key, pending) in &mut mixer.bank.clips {
            if pending.take().is_some() {
                mixer.output.as_mut().unwrap().prepare_fixture(key);
            }
        }
        let count = 2 * (RATE as f32 * FRAME).round() as usize;
        out.extend((0..count).map(|_| self.samples.next().unwrap_or(0.0)));
    }

    /// The land in view, and how loud each of its beds is.
    fn land(&self) -> [f32; 10] {
        let (lie, beds) = self.app.world().non_send::<Mixer>().nature.state();
        let mut all = [0.0; 10];
        all[..5].copy_from_slice(&[lie.land, lie.woods, lie.river, lie.sea, lie.bare]);
        all[5..].copy_from_slice(&beds);
        all
    }

    /// What has begun to sound since last asked.
    fn heard(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.app.world_mut().non_send_mut::<Mixer>().log)
    }
}

fn number(name: &str, usual: f32) -> f32 {
    let given = std::env::var(name).ok();
    given.and_then(|n| n.parse().ok()).unwrap_or(usual)
}

fn folder() -> std::path::PathBuf {
    let folder = std::path::PathBuf::from("../target/match");
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn write_wav(path: &std::path::Path, samples: &[f32]) {
    let bytes = (samples.len() * 2) as u32;
    let rate = RATE as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 2].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([rate, rate * 4].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([4u16, 16].iter().flat_map(|n| n.to_le_bytes()));
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(
        samples
            .iter()
            .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()),
    );
    std::fs::write(path, out).unwrap();
}

/// How many times a minute each sound is heard through a whole match, from
/// close by, from the usual height and from high up, and how high the mix
/// peaks: without music at the usual settings, or with `LOUD=1` with
/// everything as loud as it goes.
#[test]
#[ignore = "plays a whole match three times over"]
fn count_a_match() {
    let minutes = number("MINUTES", 40.0);
    let seed = number("SEED", SEED) as u64;
    let zooms = [0.6, 1.0, 2.4];
    let counted: Vec<_> = std::thread::scope(|threads| {
        let runs = zooms.map(|zoom| {
            threads.spawn(move || {
                let mut settings = Settings {
                    music_volume: 0.0,
                    ..Settings::default()
                };
                if number("LOUD", 0.0) > 0.0 {
                    settings.master_volume = 1.0;
                    settings.music_volume = 1.0;
                    settings.effects_volume = 1.0;
                    settings.ambience_volume = 1.0;
                }
                let mut play = Rehearsal::new(seed, zoom, settings);
                let mut heard = BTreeMap::<(u8, u8), u32>::new();
                let mut spent = [0.0f32; 5];
                let mut land = [[0.0f32; 10]; 5];
                let mut lines = String::from("second,era,fights,cue\n");
                let (mut peak, mut power, mut frames) = (0.0f32, Vec::new(), 0u32);
                let mut out = Vec::new();
                while play.seconds() < 60.0 * minutes {
                    out.clear();
                    play.frame(&mut out);
                    peak = out.iter().fold(peak, |p, s| p.max(s.abs()));
                    if frames.is_multiple_of(30) {
                        power.push(0.0);
                    }
                    frames += 1;
                    *power.last_mut().unwrap() += out.iter().map(|s| s * s).sum::<f32>();
                    let era = play.era();
                    spent[era as usize] += FRAME / 60.0;
                    let second = play.seconds();
                    for (sum, now) in land[era as usize].iter_mut().zip(play.land()) {
                        *sum += now * FRAME / 60.0;
                    }
                    for cue in play.heard() {
                        *heard.entry((cue as u8, era)).or_default() += 1;
                        lines += &format!("{second:.1},{era},{},{cue:?}\n", play.fights);
                    }
                    if frames.is_multiple_of(300) {
                        lines += &format!("{second:.1},{era},{},-\n", play.fights);
                    }
                }
                std::fs::write(folder().join(format!("heard-{zoom}.csv")), lines).unwrap();
                let levels: Vec<String> = power
                    .iter()
                    .map(|p| format!("{:.1}", 10.0 * (p / (2 * RATE) as f32).max(1e-9).log10()))
                    .collect();
                std::fs::write(
                    folder().join(format!("level-{zoom}.txt")),
                    levels.join("\n"),
                )
                .unwrap();
                for (sums, minutes) in land.iter_mut().zip(spent) {
                    sums.iter_mut().for_each(|sum| *sum /= minutes.max(0.01));
                }
                (zoom, heard, spent, peak, land)
            })
        });
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    println!("a minute, in each of the player's eras 1 to 4");
    for (zoom, _, spent, peak, land) in &counted {
        println!(
            "zoom {zoom}: minutes {:.1?}, highest peak {peak:.2}",
            &spent[1..]
        );
        println!("  land woods river sea bare in view; forest river sea wind night heard");
        for (era, sums) in land.iter().enumerate().skip(1) {
            println!("  era {era}: {sums:.2?}");
        }
    }
    for cue in Cue::all() {
        let mut line = format!("{:12}", format!("{cue:?}"));
        for (_, heard, spent, ..) in &counted {
            line += "  |";
            for era in 1..=4u8 {
                let n = heard.get(&(cue as u8, era)).copied().unwrap_or(0);
                let minutes = spent[era as usize];
                line += &if minutes < 0.5 {
                    "      ".to_owned()
                } else {
                    format!("{:6.2}", n as f32 / minutes)
                };
            }
        }
        if line.chars().any(|c| ('1'..='9').contains(&c)) {
            println!("{line}");
        }
    }
}

/// Scenes of one match as sound files: the second each starts at, how long it
/// is and how far out the camera is. `SCENES=90:15:0.8,...` picks others.
#[test]
#[ignore = "writes sound files to target/match"]
fn record_a_match() {
    let scenes = std::env::var("SCENES").unwrap_or_else(|_| SCENES.to_owned());
    let seed = number("SEED", SEED) as u64;
    let mut play = Rehearsal::new(seed, 1.0, Settings::default());
    for (i, scene) in scenes.split(',').enumerate() {
        let numbers: Vec<f32> = scene.split(':').map(|n| n.parse().unwrap()).collect();
        let [from, seconds, zoom] = numbers[..] else {
            panic!("{scene}: a start, a length and a zoom");
        };
        // Long enough for the wind and the water to come up.
        play.skip_to(from - 8.0);
        play.zoom = zoom;
        let mut out = Vec::new();
        for _ in 0..(8.0 / FRAME) as usize {
            out.clear();
            play.frame(&mut out);
        }
        play.heard();
        out.clear();
        for _ in 0..(seconds / FRAME) as usize {
            play.frame(&mut out);
        }
        let peak = out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        println!(
            "{i}: from {from} s, era {}, peak {peak:.2}: {:?}",
            play.era(),
            play.heard()
        );
        write_wav(&folder().join(format!("scene-{i}.wav")), &out);
    }
}

/// A battle of the match, and the same battle with nine squadrons coming over
/// it: what is still heard of the battle, and how loud it all is, second by
/// second. Both are written to `target/match`.
#[test]
#[ignore = "plays a battle twice, and writes sound files to target/match"]
fn raid_over_a_battle() {
    let from = number("FROM", 2310.0);
    let seconds = number("LENGTH", 16.0);
    let run = |raided: bool| {
        let mut play = Rehearsal::new(number("SEED", SEED) as u64, 1.0, Settings::default());
        play.skip_to(from - 8.0);
        let mut out = Vec::new();
        for _ in 0..(8.0 / FRAME) as usize {
            out.clear();
            play.frame(&mut out);
        }
        play.heard();
        out.clear();
        if raided {
            play.raid = Some(Raid {
                from: play.session().tick(),
                over: play.at,
                guns: PlayerId(1),
            });
        }
        let mut voices = 0;
        for _ in 0..(seconds / FRAME) as usize {
            play.frame(&mut out);
            voices = voices.max(play.app.world().non_send::<Mixer>().voices.len());
        }
        let name = if raided { "raid" } else { "battle" };
        write_wav(&folder().join(format!("{name}.wav")), &out);
        let mut counts = BTreeMap::<u8, (Cue, u32)>::new();
        for cue in play.heard() {
            counts.entry(cue as u8).or_insert((cue, 0)).1 += 1;
        }
        let level = |part: &[f32]| {
            let power = part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32;
            10.0 * power.max(1e-9).log10()
        };
        let levels: Vec<f32> = out.chunks(2 * RATE).map(level).collect();
        let peak = out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        (counts, levels, level(&out), peak, voices)
    };
    let (alone, raided) = std::thread::scope(|threads| {
        let raided = threads.spawn(|| run(true));
        (run(false), raided.join().unwrap())
    });
    println!("times heard, of the battle alone and with the raid");
    let cues: std::collections::BTreeSet<u8> =
        alone.0.keys().chain(raided.0.keys()).copied().collect();
    for cue in cues {
        let times = |of: &BTreeMap<u8, (Cue, u32)>| of.get(&cue).map_or(0, |(_, n)| *n);
        let (cue, _) = alone.0.get(&cue).or(raided.0.get(&cue)).unwrap();
        println!(
            "{:12}{:5}{:5}",
            format!("{cue:?}"),
            times(&alone.0),
            times(&raided.0)
        );
    }
    println!("loudness by the second, in dB");
    println!("  alone {:.0?}\n  raid  {:.0?}", alone.1, raided.1);
    println!(
        "in all {:.1} and {:.1} dB, peaks {:.2} and {:.2}, at most {} and {} sounds at once",
        alone.2, raided.2, alone.3, raided.3, alone.4, raided.4
    );
}

/// The scenes of `docs/audio-preview.mp3`: a quiet town, a night, blades and
/// bows, and a battle with tanks.
const SCENES: &str = "258:15:0.8,1089:15:0.8,1582:18:1.0,2310:20:1.0";

/// A listening copy, switching companies every three seconds. Use the
/// desktop mixer at the default levels, with one cue from each empire.
#[test]
#[ignore = "writes the unit and battlefield sampler"]
fn record_companies() {
    let (mut out, mut samples) = Output::offline();
    let settings = Settings::default();
    for key in replies::COMPANIES
        .iter()
        .flat_map(|company| company.files)
        .chain([
            "select",
            "order",
            "attack_order",
            "clash",
            "spear",
            "bow",
            "hit",
            nature::RANKS.file,
            "last_ferry",
        ])
    {
        out.prepare_fixture(key);
    }
    let music = out
        .play("last_ferry", music::volume(&settings, false), 0., 1.)
        .unwrap();
    // Begin as the hand drum joins the flute.
    samples.by_ref().take(20 * RATE * 2).for_each(drop);
    let mut mixer = Mixer {
        output: Some(out),
        ..default()
    };
    let mut recording = Vec::new();
    let cues = [
        Cue::Ready,
        Cue::March,
        Cue::Labour,
        Cue::Charge,
        Cue::Ready,
        Cue::March,
        Cue::Charge,
        Cue::Labour,
        Cue::Charge,
    ];
    for frame in 0..36 * 30 {
        if frame % 90 == 60 && frame / 90 < cues.len() {
            let slot = frame / 90;
            mixer.scene.company = Some(&replies::COMPANIES[slot]);
            let cue = cues[slot];
            mixer.requests.notify(match cue {
                Cue::Charge => Cue::AttackOrder,
                Cue::Ready => Cue::Select,
                _ => Cue::Order,
            });
            mixer.requests.notify(cue);
        }
        // Two small volleys, then leave the distant ranks in the open.
        let blow = match frame {
            626 | 665 | 819 => Some((Cue::Bow, -0.42)),
            644 | 684 | 838 => Some((Cue::Hit, 0.28)),
            712 | 758 | 893 => Some((Cue::Clash, 0.31)),
            739 | 799 | 917 => Some((Cue::Spear, -0.15)),
            _ => None,
        };
        if let Some((cue, pan)) = blow {
            mixer.requests.offer(cue, Source { volume: 0.68, pan });
        }
        music.set_volume(
            music::volume(&settings, false) * ((36.0 - frame as f32 * FRAME) / 3.0).min(1.0),
        );
        mixer.play(FRAME, &settings);
        let len = (frame + 1) * RATE / 30 * 2;
        recording.extend(samples.by_ref().take(len - recording.len()));
    }
    assert_eq!(mixer.log.iter().filter(|cue| cue.spoken()).count(), 9);
    write_wav(&folder().join("companies.wav"), &recording);
}
