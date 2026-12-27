//! One Conquest save contains the strategic position and, if the player is
//! in battle, that battle's checkpoint. Replace them together. The list of
//! campaigns needs only the first line, even for a long battle.

use std::sync::LazyLock;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use shared::{AiDifficulty, Ruler};
use sim::conquest::{Board, Campaign, Neutral, Route, Starts};

use crate::save_load::{clean_name, now_seconds, SaveBody};

const FORMAT: u32 = 1;
// Bound the first line, the base64 file and the inflated RON independently.
const MAX_HEADER: usize = 2048;
const MAX_FILE: usize = 32 << 20;
const MAX_BODY: usize = 256 << 20;
const DAMAGED: &str = "This campaign save is damaged or incomplete.";
const TOO_LARGE: &str = "This campaign save is too large.";

static EMPIRES: LazyLock<sim::EmpireData> = LazyLock::new(sim::load_empire_data);
static WORLD: LazyLock<Result<Board, String>> = LazyLock::new(|| Board::world(&EMPIRES));

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Run {
    pub campaign: Campaign,
    pub ruler: Ruler,
    pub difficulty: AiDifficulty,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chronicle: Option<super::chronicle::Chronicle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<Bookmark>,
}

/// Presentation only. A map checkpoint may be inspecting the far side
/// of the world, well away from the army giving the next order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Bookmark {
    pub province: String,
    pub army: Option<String>,
    pub camera: [f32; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Entry {
    // The location comes from storage, never from the contents of a save.
    #[serde(skip)]
    pub key: String,
    pub name: String,
    pub when: u64,
    pub turn: u32,
    pub empire: String,
    pub battle: bool,
}

#[derive(Serialize, Deserialize)]
struct Header {
    format: u32,
    board: u64,
    entry: Entry,
}

// A renamed province keeps its identity. A different route or neutral
// challenge can change the meaning of a saved order, even with the same IDs.
fn revision(board: &Board) -> u64 {
    let mut hash = shared::StateHasher::new();
    hash.len(board.provinces().len());
    for (id, province) in board.provinces() {
        hash.str(id);
        hash.u8(match province.neutral {
            Neutral::Claim => 0,
            Neutral::Settle => 1,
            Neutral::Hold => 2,
            Neutral::Stronghold => 3,
        });
        hash.len(province.routes.len());
        for (to, route) in &province.routes {
            hash.str(to);
            hash.bool(*route == Route::Sea);
        }
    }
    for (id, empire) in board.capitals(Starts::Historical, 0) {
        hash.str(&id);
        hash.str(&empire.0);
    }
    hash.finish()
}

fn check_key(key: &str) -> Result<(), String> {
    if key == "continue"
        || key.strip_prefix("slot-").is_some_and(|id| {
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
    {
        Ok(())
    } else {
        Err("Invalid campaign save slot.".into())
    }
}

// Check both ways, so a late checkpoint can't replace a good save either.
// A pending expedition can still be on the map, before a match exists.
fn check_run(board: &Board, run: &Run, battle: Option<&SaveBody>) -> Result<(), String> {
    run.campaign.validate(board)?;
    if !AiDifficulty::ALL.contains(&run.difficulty) {
        return Err("This campaign uses an unavailable difficulty.".into());
    }
    if run.ruler.empire != run.campaign.human || !EMPIRES.is_ruler(&run.ruler) {
        return Err("This ruler cannot lead the campaign's empire.".into());
    }
    if let Some(body) = battle {
        let sim = &body.sim;
        let Some((pending, encounter)) = run.campaign.pending().zip(sim.encounter.as_ref()) else {
            return Err("This save has a battle without a matching expedition.".into());
        };
        if pending.card != encounter.card
            || pending.supplies != encounter.supplies
            || pending.deployment != encounter.deployment
            || pending.seed != encounter.seed
            || pending.token != encounter.token
            || sim.seed != encounter.seed
            || sim.setup != encounter.setup
            || sim.setup.difficulty != run.difficulty
            || sim.setup.rulers.first().and_then(Option::as_ref) != Some(&run.ruler)
        {
            return Err("This battle belongs to a different expedition.".into());
        }
    }
    Ok(())
}

fn encode(name: &str, when: u64, run: &Run, battle: Option<&SaveBody>) -> Result<String, String> {
    let board = WORLD.as_ref().map_err(Clone::clone)?;
    check_run(board, run, battle)?;
    let name = clean_name(name);
    if name.is_empty() {
        return Err("Give this campaign a name.".into());
    }
    let header = Header {
        format: FORMAT,
        board: revision(board),
        entry: Entry {
            key: String::new(),
            name,
            when,
            turn: run.campaign.completed_turns.checked_add(1).ok_or(DAMAGED)?,
            empire: EMPIRES.empires[&run.ruler.empire].name.clone(),
            battle: battle.is_some(),
        },
    };
    pack(&header, run, battle)
}

fn pack(header: &Header, run: &Run, battle: Option<&SaveBody>) -> Result<String, String> {
    let mut text = ron::to_string(header).map_err(|e| e.to_string())?;
    let body = ron::to_string(&(run, battle)).map_err(|e| e.to_string())?;
    if text.len() > MAX_HEADER || body.len() > MAX_BODY {
        return Err(TOO_LARGE.into());
    }
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(body.as_bytes(), 6);
    let encoded_len = base64::encoded_len(packed.len(), true).ok_or(TOO_LARGE)?;
    if encoded_len > MAX_FILE - text.len() - 1 {
        return Err(TOO_LARGE.into());
    }
    text.push('\n');
    STANDARD.encode_string(packed, &mut text);
    Ok(text)
}

fn header(line: &str) -> Result<Header, String> {
    if line.len() > MAX_HEADER {
        return Err(DAMAGED.into());
    }
    ron::from_str(line).map_err(|_| DAMAGED.into())
}

fn decode(text: &str, board: &Board) -> Result<(Run, Option<SaveBody>), String> {
    if text.len() > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    let (line, encoded) = text.split_once('\n').ok_or(DAMAGED)?;
    let header = header(line)?;
    if header.format != FORMAT {
        return Err("This campaign was saved in a different version of the game.".into());
    }
    if header.board != revision(board) {
        return Err("This campaign was saved on a different world map.".into());
    }
    let packed = STANDARD.decode(encoded.trim_end()).map_err(|_| DAMAGED)?;
    let body = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&packed, MAX_BODY)
        .map_err(|_| DAMAGED)?;
    let (mut run, battle): (Run, Option<SaveBody>) =
        ron::de::from_bytes(&body).map_err(|_| DAMAGED)?;
    check_run(board, &run, battle.as_ref())?;
    // A damaged optional replay must not make a playable campaign inaccessible.
    if run
        .chronicle
        .as_ref()
        .is_some_and(|h| !h.valid(board, &run.campaign))
    {
        run.chronicle = None;
    }
    if Some(header.entry.turn) != run.campaign.completed_turns.checked_add(1)
        || header.entry.battle != battle.is_some()
    {
        return Err(DAMAGED.into());
    }
    Ok((run, battle))
}

// Even an unreadable slot can be deleted to make room in the browser.
fn listed(key: &str, line: &str) -> Entry {
    let mut entry = header(line).map(|h| h.entry).unwrap_or_else(|_| Entry {
        key: String::new(),
        name: "Unreadable campaign".into(),
        when: 0,
        turn: 0,
        empire: String::new(),
        battle: false,
    });
    entry.key = key.to_owned();
    entry
}

pub(super) fn list() -> Vec<Entry> {
    let Ok(store) = Store::open() else {
        return Vec::new();
    };
    store.list()
}

impl Store {
    fn list(&self) -> Vec<Entry> {
        let mut entries = self.entries();
        entries.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| a.key.cmp(&b.key)));
        entries
    }
}

pub(super) fn write(
    key: &str,
    name: &str,
    run: &Run,
    battle: Option<&SaveBody>,
) -> Result<(), String> {
    check_key(key)?;
    Store::open()?.write(key, &encode(name, now_seconds(), run, battle)?)
}

pub(super) fn load(key: &str, board: &Board) -> Result<(Run, Option<SaveBody>), String> {
    check_key(key)?;
    decode(&Store::open()?.read(key)?, board)
}

pub(super) fn delete(key: &str) -> Result<(), String> {
    check_key(key)?;
    Store::open()?.delete(key)
}

#[cfg(not(target_arch = "wasm32"))]
struct Store(std::path::PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl Store {
    const EXTENSION: &str = "campaign";

    fn open() -> Result<Self, String> {
        // Keep a copy running with RISE_SAVES_DIR isolated, too.
        let root = match std::env::var_os("RISE_SAVES_DIR") {
            Some(path) => path.into(),
            None => dirs::data_local_dir()
                .ok_or("Cannot find the local game data folder.")?
                .join("rise-rts"),
        };
        Ok(Self(root.join("conquest")))
    }

    fn path(&self, key: &str) -> std::path::PathBuf {
        self.0.join(key).with_extension(Self::EXTENSION)
    }

    fn entries(&self) -> Vec<Entry> {
        use std::io::{BufRead, BufReader, Read};

        let Ok(files) = std::fs::read_dir(&self.0) else {
            return Vec::new();
        };
        files
            .flatten()
            .filter_map(|file| {
                let path = file.path();
                if path.extension()?.to_str()? != Self::EXTENSION
                    || !file.file_type().ok()?.is_file()
                {
                    return None;
                }
                let key = path.file_stem()?.to_str()?;
                check_key(key).ok()?;
                let file = std::fs::File::open(&path).ok()?;
                let mut line = String::new();
                let _ = BufReader::new(file.take(MAX_HEADER as u64 + 1)).read_line(&mut line);
                Some(listed(key, line.trim_end_matches('\n')))
            })
            .collect()
    }

    fn read(&self, key: &str) -> Result<String, String> {
        use std::io::Read;

        let mut text = String::new();
        std::fs::File::open(self.path(key))
            .and_then(|file| file.take(MAX_FILE as u64 + 1).read_to_string(&mut text))
            .map_err(|e| format!("Cannot read this campaign. {e}"))?;
        Ok(text)
    }

    fn write(&self, key: &str, text: &str) -> Result<(), String> {
        use std::fs::{self, File};
        use std::io::Write;

        fs::create_dir_all(&self.0)
            .map_err(|e| format!("Cannot create the campaign folder. {e}"))?;
        let path = self.path(key);
        // Each writer owns its temporary file. Close it before replacing the
        // destination on Windows. Never remove the previous save first.
        let nonce = getrandom::u64().map_err(|e| e.to_string())?;
        let part = path.with_extension(format!("{nonce:x}.part"));
        let mut file =
            File::create_new(&part).map_err(|e| format!("Cannot create a campaign save. {e}"))?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        written.and_then(|_| fs::rename(&part, path)).map_err(|e| {
            let _ = fs::remove_file(part);
            format!("Cannot save this campaign. {e}")
        })
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(key))
            .map_err(|e| format!("Cannot delete this campaign. {e}"))
    }
}

#[cfg(target_arch = "wasm32")]
struct Store(web_sys::Storage);

#[cfg(target_arch = "wasm32")]
impl Store {
    const PREFIX: &str = "rise-rts.conquest.";

    fn open() -> Result<Self, String> {
        web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .map(Self)
            .ok_or_else(|| {
                "Allow this site to store data to keep campaigns in this browser.".into()
            })
    }

    fn entries(&self) -> Vec<Entry> {
        (0..self.0.length().unwrap_or(0))
            .filter_map(|index| {
                let name = self.0.key(index).ok()??;
                let key = name.strip_prefix(Self::PREFIX)?;
                check_key(key).ok()?;
                let text = self.0.get_item(&name).ok()??;
                Some(listed(key, text.split('\n').next()?))
            })
            .collect()
    }

    fn read(&self, key: &str) -> Result<String, String> {
        self.0
            .get_item(&format!("{}{key}", Self::PREFIX))
            .map_err(|_| "The browser could not read this campaign.")?
            .ok_or_else(|| "This campaign is no longer in the browser.".into())
    }

    fn write(&self, key: &str, text: &str) -> Result<(), String> {
        // A single setItem leaves the previous value intact on quota failure.
        self.0
            .set_item(&format!("{}{key}", Self::PREFIX), text)
            .map_err(|error| {
                let name = js_sys::Reflect::get(&error, &"name".into())
                    .ok()
                    .and_then(|n| n.as_string());
                match name.as_deref() {
                    Some("QuotaExceededError" | "NS_ERROR_DOM_QUOTA_REACHED") => {
                        "Browser storage is full. Delete an older save and try again.".into()
                    }
                    _ => "Cannot save this campaign. Check that site storage is allowed.".into(),
                }
            })
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.0
            .remove_item(&format!("{}{key}", Self::PREFIX))
            .map_err(|_| "The browser could not delete this campaign.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EmpireId, LeaderId};
    use sim::conquest::Outcome;

    fn rome(starts: Starts) -> (Board, Run) {
        let board = Board::world(&EMPIRES).unwrap();
        let ruler = Ruler {
            empire: EmpireId::new("romans"),
            leader: LeaderId::new("julius_caesar"),
        };
        let campaign = Campaign::new(&board, ruler.empire.clone(), starts, u64::MAX).unwrap();
        let run = Run {
            campaign,
            ruler,
            difficulty: AiDifficulty::Hard,
            chronicle: None,
            bookmark: None,
        };
        (board, run)
    }

    #[test]
    fn the_first_line_describes_the_saved_world_without_unpacking_it() {
        let (board, mut run) = rome(Starts::Shuffled);
        run.campaign.completed_turns = 12;
        let text = encode("  Über\n Rome / 2 ", 123, &run, None).unwrap();
        assert_eq!(text.lines().count(), 2);
        let entry = listed("slot-1", text.lines().next().unwrap());
        assert_eq!(entry.key, "slot-1");
        assert_eq!(entry.name, "Über Rome / 2");
        assert_eq!(entry.empire, "Roman Empire");
        assert_eq!((entry.when, entry.turn, entry.battle), (123, 13, false));
        let (loaded, battle) = decode(&text, &board).unwrap();
        assert_eq!(loaded.campaign, run.campaign);
        assert_eq!(loaded.ruler, run.ruler);
        assert_eq!(loaded.difficulty, run.difficulty);
        assert!(battle.is_none());
    }

    #[test]
    fn an_older_campaign_can_start_a_partial_replay_and_discard_bad_history() {
        use crate::conquest::chronicle::Method;
        let (board, run) = rome(Starts::Historical);
        let old = encode("Old", 1, &run, None).unwrap();
        let (mut loaded, _) = decode(&old, &board).unwrap();
        assert!(loaded.chronicle.is_none());
        loaded.campaign.attack(&board, "italy", "gaul").unwrap();
        let token = loaded.campaign.pending().unwrap().token;
        let events = loaded
            .campaign
            .resolve(&board, token, Outcome::Victory)
            .unwrap();
        loaded.record(&board, &events, 0, Some(Method::Fought(120)));
        let text = encode("New", 2, &loaded, None).unwrap();
        let (mut other, _) = decode(&text, &board).unwrap();
        assert_eq!(other.steps().len(), 1);
        assert_eq!(other.steps()[0].method, Method::Fought(120));
        let history = other.chronicle.as_mut().unwrap();
        assert_eq!(history.since, Some(1));
        history.steps[0].to = "unknown".into();
        let damaged = encode("Bad replay", 3, &other, None).unwrap();
        let (recovered, _) = decode(&damaged, &board).unwrap();
        assert!(recovered.chronicle.is_none());
        assert_eq!(recovered.campaign, loaded.campaign);
    }

    #[test]
    fn a_pending_expedition_can_be_kept_before_the_battle_begins() {
        let (board, mut run) = rome(Starts::Historical);
        run.campaign.fortify(&board, "italy").unwrap();
        run.campaign.attack(&board, "italy", "gaul").unwrap();
        let pending = run.campaign.pending().unwrap().token;
        let text = encode("At the frontier", 1, &run, None).unwrap();
        let (mut other, checkpoint) = decode(&text, &board).unwrap();
        assert!(checkpoint.is_none());
        assert_eq!(other.campaign, run.campaign);
        run.campaign
            .resolve(&board, pending, Outcome::Victory)
            .unwrap();
        other
            .campaign
            .resolve(&board, pending, Outcome::Defeat)
            .unwrap();
        assert_ne!(other.campaign.position, run.campaign.position);
        let (original, _) = decode(&text, &board).unwrap();
        assert_eq!(original.campaign.pending().unwrap().token, pending);
    }

    #[test]
    fn only_the_pending_battles_own_checkpoint_can_travel_with_the_campaign() {
        let (board, mut run) = rome(Starts::Historical);
        run.campaign.attack(&board, "italy", "gaul").unwrap();
        let pending = run.campaign.pending().unwrap();
        let encounter = run.pending().unwrap();
        let mut runtime = encounter.start(20).unwrap();
        runtime.step();
        let body = SaveBody {
            view: crate::save_load::SavedView {
                color: 3,
                ..Default::default()
            },
            sim: runtime.save().unwrap(),
        };
        let text = encode("Gaul", 1, &run, Some(&body)).unwrap();
        let meta = header(text.lines().next().unwrap()).unwrap();
        assert!(meta.entry.battle);
        let (loaded, checkpoint) = decode(&text, &board).unwrap();
        assert_eq!(loaded.campaign, run.campaign);
        let checkpoint = checkpoint.unwrap();
        assert_eq!(checkpoint.view, body.view);
        assert_eq!(checkpoint.sim.tick, body.sim.tick);
        let resumed = sim::SimRuntime::restore(&checkpoint.sim).unwrap();
        assert_eq!(resumed.encounter(), Some(&encounter));

        let rejected = |run: &Run, body: &SaveBody| {
            assert!(encode("Gaul", 1, run, Some(body)).is_err());
            let forged = pack(&meta, run, Some(body)).unwrap();
            assert!(decode(&forged, &board).is_err());
        };
        let mut finished = run.clone();
        finished
            .campaign
            .resolve(&board, pending.token, Outcome::Victory)
            .unwrap();
        rejected(&finished, &body);
        let mut stale = body.clone();
        stale.sim.encounter.as_mut().unwrap().token ^= 1;
        rejected(&run, &stale);
        let mut stale = body.clone();
        stale.sim.seed ^= 1;
        stale.sim.encounter.as_mut().unwrap().seed ^= 1;
        rejected(&run, &stale);
        let mut stale = body.clone();
        stale.sim.encounter.as_mut().unwrap().card = Some(sim::conquest::Card::Provisions);
        rejected(&run, &stale);
        let mut stale = body.clone();
        stale
            .sim
            .encounter
            .as_mut()
            .unwrap()
            .supplies
            .as_mut()
            .unwrap()[1]
            .wood += 1;
        rejected(&run, &stale);
        let mut stale = body.clone();
        stale
            .sim
            .encounter
            .as_mut()
            .unwrap()
            .deployment
            .as_mut()
            .unwrap()
            .strength += 1;
        rejected(&run, &stale);
        let mut plain = body;
        plain.sim.encounter = None;
        rejected(&run, &plain);
    }

    #[test]
    fn a_damaged_file_or_different_world_is_refused() {
        let (board, run) = rome(Starts::Historical);
        let good = encode("First", 1, &run, None).unwrap();
        let (line, body) = good.split_once('\n').unwrap();
        for broken in [
            line.to_owned(),
            format!("garbage\n{body}"),
            format!("{line}\n!"),
            format!("{line}\n{}", STANDARD.encode(b"not compressed")),
            format!("{line}\n{}", &body[..body.len() / 2]),
            format!(
                "{line}\n{}",
                STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(b"()", 6))
            ),
            format!("{}{line}\n{body}", " ".repeat(MAX_HEADER)),
        ] {
            assert!(decode(&broken, &board).is_err());
        }
        let mut meta = header(line).unwrap();
        meta.format += 1;
        assert!(decode(&pack(&meta, &run, None).unwrap(), &board).is_err());
        meta.format = FORMAT;
        meta.board ^= 1;
        assert!(decode(&pack(&meta, &run, None).unwrap(), &board).is_err());
        meta.board ^= 1;
        meta.entry.turn = 0;
        assert!(decode(&pack(&meta, &run, None).unwrap(), &board).is_err());
        meta.entry.turn = 1;
        meta.entry.battle = true;
        assert!(decode(&pack(&meta, &run, None).unwrap(), &board).is_err());
    }

    #[test]
    fn loading_checks_the_position_ruler_and_difficulty() {
        let (board, run) = rome(Starts::Historical);
        let good = encode("First", 1, &run, None).unwrap();
        let meta = header(good.lines().next().unwrap()).unwrap();
        let rejected = |bad: &Run| {
            assert!(encode("First", 1, bad, None).is_err());
            assert!(decode(&pack(&meta, bad, None).unwrap(), &board).is_err());
        };
        let mut bad = run.clone();
        bad.ruler.leader = LeaderId::new("unknown");
        rejected(&bad);
        let mut bad = run.clone();
        bad.campaign.human = EmpireId::new("french");
        rejected(&bad);
        let mut bad = run.clone();
        bad.difficulty = AiDifficulty::Peaceful;
        rejected(&bad);
        let mut bad = run.clone();
        bad.campaign.completed_turns = u32::MAX;
        rejected(&bad);
        let mut bad = run;
        bad.campaign.position = rome(Starts::Shuffled).1.campaign.position;
        rejected(&bad);
    }

    #[test]
    fn only_generated_slot_keys_are_paths() {
        for key in ["continue", "slot-1234567", "slot-1234567-2"] {
            assert!(check_key(key).is_ok());
        }
        for key in [
            "",
            "slot-",
            "quick-save",
            "../saves",
            "slot-..\\saves",
            "slot-/x",
            "slot-1.save",
            "slot-a:b",
        ] {
            assert!(check_key(key).is_err());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn replacing_and_deleting_a_slot_leaves_other_campaigns_and_skirmishes_alone() {
        use std::fs;

        let dir =
            std::env::temp_dir().join(format!("rise-conquest-{:x}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let store = Store(dir.clone());
        let (board, mut run) = rome(Starts::Historical);
        let first = encode("Before", 1, &run, None).unwrap();
        store.write("continue", &first).unwrap();
        store.write("slot-1", &first).unwrap();
        let normal = dir.join("continue.save");
        fs::write(&normal, "skirmish").unwrap();
        // An interrupted write is neither listed nor read as a campaign.
        fs::write(dir.join("continue.123.part"), &first[..10]).unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.read("continue").unwrap(), first);
        run.campaign.attack(&board, "italy", "gaul").unwrap();
        let second = encode("After", 2, &run, None).unwrap();
        store.write("continue", &second).unwrap();
        let entries = store.list();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "After");
        assert_eq!(entries[1].key, "slot-1");
        assert_eq!(
            decode(&store.read("continue").unwrap(), &board)
                .unwrap()
                .0
                .campaign,
            run.campaign
        );
        // A failed rename leaves no new temporary file behind.
        fs::create_dir(store.path("slot-2")).unwrap();
        let before = fs::read_dir(&dir).unwrap().count();
        assert!(store.write("slot-2", &second).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), before);
        store.delete("continue").unwrap();
        assert!(store.read("continue").is_err());
        assert_eq!(store.read("slot-1").unwrap(), first);
        assert_eq!(fs::read_to_string(normal).unwrap(), "skirmish");
        fs::remove_dir_all(dir).unwrap();
    }
}
