//! A campaign slot always contains the campaign and, when appropriate,
//! the exact live battle. The regular save menu only knows skirmishes.

use super::*;
use crate::save_load::{ago, clean_name, now_seconds};
use crate::ui::theme::palette::*;
use chart::{button, heading, note};

pub(super) struct Dialog {
    entries: Vec<archive::Entry>,
    save: bool,
    name: String,
    pending: Option<String>,
    confirm: Option<String>,
}

enum Action {
    Save,
    Delete(String),
    Load(String),
    Close,
}

impl Conquest {
    pub(crate) fn open_archive(&mut self, save: bool) {
        let Some(world) = &self.world else { return };
        if save && world.run.is_none() {
            return;
        }
        self.error = None;
        let name = world
            .run
            .as_ref()
            .map(|r| {
                format!(
                    "{} · Turn {}",
                    world.board.provinces()[&world.selected].name,
                    r.campaign.completed_turns + 1
                )
            })
            .unwrap_or_default();
        self.dialog = Some(Dialog {
            entries: if world.run.is_none() {
                world.entries.clone()
            } else if save {
                vec![]
            } else {
                archive::list()
            },
            save,
            name,
            pending: None,
            confirm: None,
        });
    }

    pub(crate) fn checkpoint(
        &self,
        name: &str,
        from: SaveFrom,
        body: &SaveBody,
    ) -> Result<(), String> {
        let run = self
            .world
            .as_ref()
            .and_then(|w| w.run.as_ref())
            .ok_or("The campaign is missing.")?;
        let key = if from == SaveFrom::Screen {
            self.dialog
                .as_ref()
                .and_then(|d| d.pending.as_deref())
                .ok_or("Select a campaign save.")?
        } else {
            "continue"
        };
        archive::write(
            key,
            if from == SaveFrom::Screen {
                name
            } else {
                "Continue"
            },
            run,
            Some(body),
        )
    }

    pub(crate) fn pause_dialog(
        &mut self,
        ctx: &egui::Context,
        writer: &mut MessageWriter<SaveGameEvent>,
        report: &mut SaveReport,
    ) {
        if let Some(result) = report.saved.take() {
            match result {
                Ok(_) => {
                    self.dialog = None;
                    self.error = None;
                    return;
                }
                Err(reason) => {
                    self.error = Some(reason);
                    if let Some(d) = &mut self.dialog {
                        d.pending = None;
                    }
                }
            }
        }
        self.files(ctx, Some(writer));
    }

    pub(super) fn files(
        &mut self,
        ctx: &egui::Context,
        writer: Option<&mut MessageWriter<SaveGameEvent>>,
    ) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let Some(action) = dialog.show(ctx, self.error.as_deref()) else {
            return;
        };
        self.error = None;
        match action {
            Action::Close => self.dialog = None,
            Action::Delete(key) => match archive::delete(&key) {
                Ok(()) => {
                    dialog.confirm = None;
                    dialog.entries.retain(|entry| entry.key != key);
                    if let Some(world) = &mut self.world {
                        world.entries.retain(|entry| entry.key != key);
                    }
                }
                Err(reason) => self.error = Some(reason),
            },
            Action::Load(key) => self.order = Some(Order::Restore(key)),
            Action::Save => {
                // Never overwrite a named checkpoint, even if the player
                // gives two checkpoints the same display name.
                let key = format!("slot-{}-{:016x}", now_seconds(), random_u64());
                let name = clean_name(&dialog.name);
                if let Some(writer) = writer {
                    dialog.pending = Some(key);
                    writer.write(SaveGameEvent::named(name));
                } else if let Some(world) = self.world.as_ref() {
                    match world.checkpoint(&key, &name) {
                        Ok(()) => self.dialog = None,
                        Err(reason) => self.error = Some(reason),
                    }
                }
            }
        }
    }
}

impl Dialog {
    fn show(&mut self, ctx: &egui::Context, error: Option<&str>) -> Option<Action> {
        let view = ctx.viewport_rect();
        let width = (view.width() - 66.).clamp(230., 545.);
        let mut request = None;
        let modal = egui::Modal::new("conquest files".into())
            .frame(
                egui::Frame::new()
                    .fill(PLAQUE)
                    .stroke((1., GOLD_DIM))
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                heading(
                    ui,
                    if self.save {
                        "Save campaign"
                    } else {
                        "Load campaign"
                    },
                    23.,
                );
                if let Some(reason) = error {
                    note(ui, reason, DANGER);
                }
                if self.save {
                    note(
                        ui,
                        "Create a new checkpoint. Earlier saves stay available.",
                        PARCHMENT,
                    );
                    ui.add_space(8.);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .char_limit(48)
                            .desired_width(width),
                    );
                    ui.add_space(8.);
                    if button(
                        ui,
                        "Save checkpoint",
                        true,
                        !self.name.trim().is_empty() && self.pending.is_none(),
                    )
                    .clicked()
                    {
                        request = Some(Action::Save);
                    }
                } else if self.entries.is_empty() {
                    note(ui, "No campaigns have been saved here.", PARCHMENT);
                } else {
                    note(
                        ui,
                        "Loading replaces your current position. Save first to keep it.",
                        PARCHMENT_DIM,
                    );
                    let now = now_seconds();
                    egui::ScrollArea::vertical()
                        .max_height((view.height() - 240.).max(90.))
                        .show(ui, |ui| {
                            for entry in &self.entries {
                                ui.push_id(&entry.key, |ui| {
                                    ui.add_space(6.);
                                    ui.separator();
                                    ui.add_space(4.);
                                    note(ui, &entry.name, GOLD_BRIGHT);
                                    let stage = if entry.battle { "Battle" } else { "Map" };
                                    note(
                                        ui,
                                        format!(
                                            "{}  ·  Turn {}  ·  {}  ·  {}",
                                            entry.empire,
                                            entry.turn,
                                            stage,
                                            ago(entry.when, now)
                                        ),
                                        PARCHMENT,
                                    );
                                    ui.columns(2, |cols| {
                                        if self.confirm.as_ref() == Some(&entry.key) {
                                            if button(&mut cols[0], "Keep", false, true).clicked() {
                                                self.confirm = None;
                                            }
                                            if button(&mut cols[1], "Confirm delete", false, true)
                                                .clicked()
                                            {
                                                request = Some(Action::Delete(entry.key.clone()));
                                            }
                                        } else {
                                            if button(&mut cols[0], "Load", true, true).clicked() {
                                                request = Some(Action::Load(entry.key.clone()));
                                            }
                                            if button(&mut cols[1], "Delete", false, true).clicked()
                                            {
                                                self.confirm = Some(entry.key.clone());
                                            }
                                        }
                                    });
                                });
                            }
                        });
                }
                ui.add_space(10.);
                if button(ui, "Back", false, self.pending.is_none()).clicked() {
                    request = Some(Action::Close);
                }
            });
        if modal.should_close() && self.pending.is_none() {
            Some(Action::Close)
        } else {
            request
        }
    }
}
