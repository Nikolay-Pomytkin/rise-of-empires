//! Aiming leaves the launch button separate from both the map and the
//! button that armed the order. No hotkey or queued unit order fires it.

use super::*;
use crate::input::{InputState, MissileAim};
use shared::{
    SiloState, BLAST_RADIUS, MISSILE_COST, PREPARE_SECONDS, RELOAD_SECONDS, WARNING_SECONDS,
};

pub(super) fn show(
    ui: &mut egui::Ui,
    menu: f32,
    id: EntityId,
    session: &SimSession,
    player: &PlayerSnapshot,
    input: &mut InputState,
    running: bool,
) -> Option<GameCommand> {
    let world = session.current.as_ref()?;
    let info = session.info.as_ref()?;
    let places = Places::of(ui.available_rect_before_wrap(), menu);
    let left = world.launches_left();
    let final_shot = left == 1;
    let live = running && left > 0 && player.status == shared::PlayerStatus::Playing;
    let peace = session.peace_ticks_left() > 0;
    let can_aim = live && !peace;
    let aim = input
        .missile
        .filter(|a| a.silo == id && a.valid(world, player.id, &[id]));
    let marked = aim.and_then(|a| a.target);
    let state = world.missiles.state(id);
    let ready = world.missiles.ready(id, world.tick);
    let rate = u64::from(session.tick_rate.max(1));
    let seconds = |until: u64| until.saturating_sub(world.tick).div_ceil(rate);
    let (status, progress) = match state {
        None => ("Empty".to_owned(), None),
        Some(SiloState::Preparing { .. }) if ready => ("Ready".into(), None),
        Some(SiloState::Preparing { ready_at }) => (
            format!("Preparing · {} s", seconds(ready_at)),
            Some(1. - (ready_at - world.tick) as f32 / (PREPARE_SECONDS * rate) as f32),
        ),
        Some(SiloState::Reloading { empty_at }) => (
            format!("Reloading · {} s", seconds(empty_at)),
            Some(1. - empty_at.saturating_sub(world.tick) as f32 / (RELOAD_SECONDS * rate) as f32),
        ),
    };
    heading_at(ui, places.head, &format!("Missile · {status}"));
    let blocker = info.locked_because(BuildingType::MissileSilo, &player.researched_techs);
    let short = cost::shortfall(&MISSILE_COST, &player.resources);
    let prepare = Tile {
        title: "Prepare".into(),
        tooltip: format!("Pay for one nuclear missile. It waits here until launched. A captured silo loses its missile. After a launch the silo reloads for {RELOAD_SECONDS} seconds."),
        subtitle: if state.is_some() { status } else { String::new() },
        price: state.is_none().then_some(MISSILE_COST),
        time: format!("{PREPARE_SECONDS} s"),
        short: if state.is_none() { short } else { ResourceBundle::ZERO },
        enabled: live && state.is_none() && blocker.is_none() && short == ResourceBundle::ZERO,
        blocker, progress, mark: Some(Mark::Missile), ..Default::default()
    };
    let target = Tile {
        title: if aim.is_some() { "Cancel" } else { "Target" }.into(),
        mark: Some(if aim.is_some() { Mark::Cancel } else { Mark::AttackMove }),
        selected: aim.is_some(),
        tooltip: "Choose an explored tile anywhere on the map. Click again to move the target. Right-click or press Esc to cancel.".into(),
        enabled: can_aim && ready,
        blocker: peace.then(|| "Wait for peace to end".into()),
        ..Default::default()
    };
    let launch = Tile {
        title: if final_shot { "End match" } else { "Launch" }.into(),
        subtitle: if final_shot { "Draw" } else { "Cannot undo" }.into(),
        mark: Some(Mark::Missile),
        tooltip: format!("Fire at the marked tile. Everyone has {WARNING_SECONDS} seconds to move. All empires share the limit. The last strike ends the game in a draw."),
        enabled: can_aim && marked.is_some(),
        blocker: peace.then(|| "Wait for peace to end".into()),
        glow: can_aim && final_shot && marked.is_some(),
        ..Default::default()
    };
    let click = floating::tiles(ui, &places, &[&prepare, &target, &launch]);
    let limit = match left {
        0 => "0 left · Final strike incoming".into(),
        1 => "Last launch · Draw".into(),
        n => format!("{n} shared launches left"),
    };
    let note = if peace {
        "You can prepare a missile now. Targeting and launch open when peace ends.".to_owned()
    } else if final_shot {
        "The last strike ends the match. Only empires still playing draw.".to_owned()
    } else if let Some((x, z)) = marked {
        format!("Target ({x}, {z}) · Everyone in the ring takes damage. Launch cannot be undone.")
    } else if aim.is_some() {
        "Click explored ground. Right-click or Esc cancels.".into()
    } else {
        format!("{BLAST_RADIUS:.0} tiles · Friends and foes take damage. Cities stand. Last strike draws the match.")
    };
    let ink = if left <= 1 {
        palette::DANGER
    } else {
        palette::GOLD_BRIGHT
    };
    let area = if places.stacked {
        places.under
    } else {
        places.side
    };
    let height = floating::words(ui, area, &limit, 14., ink);
    floating::words(
        ui,
        area.with_min_y(area.top() + height + 4.),
        &note,
        12.5,
        palette::PARCHMENT,
    );
    match click {
        Some(TileClick::Primary(0)) => Some(GameCommand::PrepareMissile { silo: id }),
        Some(TileClick::Primary(1)) if can_aim => {
            input.armed = None;
            input.cancel_right_press();
            input.missile = aim.is_none().then_some(MissileAim {
                silo: id,
                target: None,
                final_shot,
            });
            None
        }
        Some(TileClick::Primary(2)) if can_aim => {
            input.missile = None;
            Some(GameCommand::LaunchMissile {
                silo: id,
                target: marked?,
                confirm_final: final_shot,
            })
        }
        _ => None,
    }
}
