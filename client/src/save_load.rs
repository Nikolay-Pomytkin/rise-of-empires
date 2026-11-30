//! Snapshot export.
//!
//! The file is a rendering snapshot, not a restorable sim. Load does not
//! rewind `SimRuntime`.

use bevy::ecs::message::Message;
use bevy::ecs::system::NonSend;
use bevy::prelude::*;

use crate::session::SimSession;

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[derive(Message, Clone)]
pub struct SaveGameEvent {
    pub name: String,
}

#[derive(Message, Clone)]
pub struct LoadGameEvent {
    pub filename: String,
}

pub struct SaveLoadPlugin;

impl Plugin for SaveLoadPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SaveGameEvent>()
            .add_message::<LoadGameEvent>()
            .add_systems(Update, (export_snapshot, note_load_unsupported));
    }
}

fn export_snapshot(mut events: MessageReader<SaveGameEvent>, session: NonSend<SimSession>) {
    for event in events.read() {
        let Some(snapshot) = session.current.clone() else {
            warn!("No snapshot to export");
            continue;
        };
        let name = sanitize(&event.name);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("rise-rts")
                .join("saves");
            if let Err(err) = std::fs::create_dir_all(&dir) {
                warn!("Could not create save directory: {err}");
                continue;
            }
            let path = dir.join(format!("{name}.snapshot.ron"));
            match ron::ser::to_string_pretty(&snapshot, ron::ser::PrettyConfig::default()) {
                Ok(text) => match std::fs::write(&path, text) {
                    Ok(()) => info!("Wrote snapshot {} (tick {})", path.display(), snapshot.tick),
                    Err(err) => warn!("Save failed: {err}"),
                },
                Err(err) => warn!("Could not encode snapshot: {err}"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            info!(
                "Snapshot '{name}' tick {} stays in memory in the browser build",
                snapshot.tick
            );
        }
    }
}

fn note_load_unsupported(mut events: MessageReader<LoadGameEvent>) {
    for event in events.read() {
        warn!(
            "Load of '{}' is not available. Snapshots are not a full sim restore.",
            event.filename
        );
    }
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "save".to_string()
    } else {
        trimmed.to_string()
    }
}
