//! Tips at the start of a match: a plaque over the map that explains one of
//! the game's rules at a time, with Previous, Next and Close, and a switch
//! to stop it coming up (`Settings::show_tips`, also on the settings
//! screen).
//!
//! Each match opens on the tip after the last one the player saw
//! (`Settings::next_tip`), so they come round in turn from one match to the
//! next. While it is open a match the client runs waits, like it does for
//! its art; one a server runs goes on. Esc closes it rather than pausing.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::session::SimSession;
use crate::settings::Settings;

/// One tip: a short title and a paragraph.
pub struct Tip {
    pub title: &'static str,
    pub text: &'static str,
}

/// Every tip, in the order they come round.
pub const TIPS: &[Tip] = &[
    Tip {
        title: "Citizens",
        text: "Citizens build everything, then work in it: put them on farms, lumber camps \
               and mines. One left idle for a while goes to the nearest building that needs \
               hands, and the idle buttons under the minimap find the rest.",
    },
    Tip {
        title: "Borders and cities",
        text: "You can only build inside your borders, and most buildings must stand within \
               a city. Each city claims the land around it. Research Civic at a library \
               to found more cities and claim more land.",
    },
    Tip {
        title: "Growing a city",
        text: "Complete five different building types in a city to grow it into a Large City \
               from the Medieval Age. Nine types make a Major City from the Industrial Age. \
               Duplicates, walls and gates do not count.",
    },
    Tip {
        title: "Ages",
        text: "Research at a library, then advance to the next age for a higher population \
               cap, more storage and new research. Each advance needs some of the last age's \
               library research done first. A second library researches a second thing at \
               the same time.",
    },
    Tip {
        title: "Storage",
        text: "Your empire can only store so much of each resource. Income past the limit is \
               lost, so spend it. Some buildings, Commerce research and every new age store \
               more.",
    },
    Tip {
        title: "Boosts",
        text: "A granary, lumber mill or smelter speeds up the work on its resource in its \
               own city. Build one of each in every city that farms, cuts wood or mines.",
    },
    Tip {
        title: "Gold and trade",
        text: "Gold comes from fishing boats at fish sites, and from caravans. Train caravans \
               at a market and they walk between two of your cities, paid each time they \
               arrive: the farther apart the cities, the more they bring in.",
    },
    Tip {
        title: "The market",
        text: "A market buys and sells food, wood, stone and oil for gold, at prices every \
               player shares. Each lot bought makes that resource dearer for everyone, each \
               lot sold cheaper, so sell what others want and buy what they don't.",
    },
    Tip {
        title: "Rare resources",
        text: "Horses, salt, copper and more lie in sites over the map. Train merchants at a \
               market and right-click a site with them: while one is camped there, its \
               bonus is yours. A site's rare shows once your age reveals it.",
    },
    Tip {
        title: "Roads",
        text: "Roads lay themselves around your buildings and on to your cities, and \
               units walk faster on them. A caravan's first trip between two cities lays a \
               trade road the caravans keep to from then on.",
    },
    Tip {
        title: "Scouting",
        text: "Ground you have never seen is black. Select a scout and press E to send it \
               exploring by itself, finding fish, forests, mountains and your rivals.",
    },
    Tip {
        title: "Counters",
        text: "Every soldier is strong against some others and weak against the rest. A mixed \
               army beats one of a kind. The wiki's Units page has the full chart of who beats \
               whom.",
    },
    Tip {
        title: "Fighting",
        text: "A move walks past enemies. Press A, then click, to attack-move: your soldiers \
               fight whatever they meet on the way. A right click on an enemy fights that one \
               until it falls.",
    },
    Tip {
        title: "Stances and patrols",
        text: "A soldier's card has three stances. Aggressive chases an enemy as far as it \
               takes, defensive chases a little way and walks back, and hold ground never \
               leaves its place. Press P, then click, to send soldiers patrolling between \
               where they stand and there.",
    },
    Tip {
        title: "Formations",
        text: "Drag with the right button to line your army up where you pressed, facing the \
               way you drag. Foot soldiers take the front, archers stand behind them, and \
               riders, vehicles and siege engines go to the back.",
    },
    Tip {
        title: "Attrition",
        text: "Enemy units inside your borders lose health as long as they stay, unless they \
               are fighting, while your own wounded heal slowly there. An attacker has to \
               keep pressing on, and a defender can wait them out.",
    },
    Tip {
        title: "Capturing cities",
        text: "Town centers are captured, never destroyed: bring one to nothing and it is \
               yours, with every building in its city. In a Capital match, lose your capital and \
               you have only until it assimilates to take it back.",
    },
    Tip {
        title: "Loot",
        text: "Bring down a rival's building and you take a fifth of what it cost, as far \
               as your stores have room. Raids on outlying farms and mines pay for themselves.",
    },
    Tip {
        title: "Walls",
        text: "From the Classical Age you can wall your border or a beach in your territory. \
               Pick Wall in the military buildings and click both ends. Gates go in by \
               themselves at roads and along it, open to you and shut to everyone else. Select \
               any finished gate to buy arrow slits for all your gates, even the ones you \
               build later.",
    },
    Tip {
        title: "Castles",
        text: "A castle shoots at enemies near its walls, and pushes its city's border \
               out. Right click it with soldiers to garrison them: each one inside adds an \
               arrow, and they come out alive if it falls.",
    },
    Tip {
        title: "Siege",
        text: "Siege engines tear down buildings from afar but do little to people. Keep them \
               behind your army: infantry and cavalry make short work of them.",
    },
    Tip {
        title: "Water",
        text: "Once you have a dockyard, every land unit rows across water by itself. \
               Only ships fight on the water: a unit rowing strikes nothing, and sent to \
               attack it comes ashore first.",
    },
    Tip {
        title: "Wonders",
        text: "There is only one of each wonder in the world, so the first to finish one \
               keeps it, and everyone else's foundations fall. A finished wonder can't be \
               attacked, and its bonus lasts as long as you hold it.",
    },
    Tip {
        title: "Rally points",
        text: "Select a building and right click the map to send what it trains there. \
               Right click a workplace to put new citizens straight to work in it.",
    },
    Tip {
        title: "Control groups",
        text: "Press Ctrl and a number to make what you have selected that number's group, \
               then the number alone to select it again; press it twice to go there. Shift \
               and the number adds the group to your selection. Each group has a tab above \
               the commands.",
    },
    Tip {
        title: "Population",
        text: "Every unit counts against your population cap. At the cap, select units you \
               can spare and press Delete (or the cross by the selection) to make room. \
               Scholars let out of a university work as citizens until you call them \
               back in.",
    },
];

/// The tips plaque.
#[derive(Resource, Default)]
pub struct Tips {
    /// Whether it is up.
    pub open: bool,
    /// The tip shown, an index into [`TIPS`].
    at: usize,
    /// Whether this match has had its chance to show them.
    offered: bool,
    /// One of the tutorial's plaques is up (`ui::tutorial`), which holds a
    /// match the same way.
    pub tutorial_holds: bool,
}

impl Tips {
    /// Whether a match the client runs waits for the plaque to close, or
    /// for one of the tutorial's.
    pub fn holds(&self) -> bool {
        self.open || self.tutorial_holds
    }

    /// Show the tips, from the one after the last seen, if the player
    /// wants them.
    fn offer(&mut self, settings: &Settings) {
        self.offered = true;
        if settings.show_tips {
            self.open = true;
            self.at = settings.next_tip % TIPS.len();
        }
    }

    fn step(&mut self, forward: bool) {
        let count = TIPS.len();
        self.at = if forward {
            (self.at + 1) % count
        } else {
            (self.at + count - 1) % count
        };
    }

    /// Put it away; the next match opens on the tip after this one.
    fn close(&mut self, settings: &mut Settings) {
        self.open = false;
        let next = (self.at + 1) % TIPS.len();
        if settings.next_tip != next {
            settings.next_tip = next;
        }
    }
}

/// Bring the tips up once a match has begun, once per match; never in the
/// tutorial, which explains things its own way.
pub fn offer_tips(
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    setup: Res<crate::game_state::GameSetupData>,
    mut tips: ResMut<Tips>,
) {
    if session.started && !tips.offered {
        // Nor in a saved match carried on, which the player knows already.
        // Nor over a replay, which is watched rather than played.
        if (setup.tutorial || session.loaded || session.watching()) && !session.remote {
            tips.offered = true;
        } else {
            tips.offer(&settings);
        }
    }
}

/// Leaving a match: the next one offers them again.
pub fn reset_tips(mut tips: ResMut<Tips>) {
    tips.open = false;
    tips.offered = false;
    tips.tutorial_holds = false;
}

/// Dev capture: no tips plaque over the map.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub fn suppress_for_capture(mut tips: ResMut<Tips>) {
    tips.open = false;
    tips.offered = true;
    tips.tutorial_holds = false;
}

const WIDTH: f32 = 340.0;
const TEXT_SIZE: f32 = 13.0;
const BUTTON_SIZE: egui::Vec2 = egui::vec2(84.0, 26.0);

pub fn ui_tips(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<Settings>,
    mut tips: ResMut<Tips>,
) {
    if !tips.open {
        return;
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        tips.close(&mut settings);
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let screen = ctx.viewport_rect();
    // A light shade over the whole map and the interface that takes the
    // pointer, so nothing is selected or ordered behind the plaque: above
    // the HUD's panels (in the middle layer), under the plaque (kept on top
    // below).
    egui::Area::new(egui::Id::new("tips_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, 0.0, theme::with_alpha(palette::INK_DEEP, 90));
        });

    let at = tips.at % TIPS.len();
    let tip = &TIPS[at];
    let mut show = settings.show_tips;
    let (mut previous, mut next, mut close) = (false, false, false);
    // The plaque over the shade, however the shade was clicked.
    ctx.move_to_top(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("tips"),
    ));
    egui::Area::new(egui::Id::new("tips"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let plaque = theme::plaque_frame()
                .inner_margin(egui::Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    let font = egui::FontId::proportional(TEXT_SIZE);
                    let body = |ui: &egui::Ui, text: &str| {
                        theme::wrapped_galley(
                            ui,
                            text,
                            font.clone(),
                            palette::PARCHMENT,
                            WIDTH,
                            usize::MAX,
                        )
                    };
                    // As tall as the longest tip, so the buttons stay put.
                    let text_height = TIPS
                        .iter()
                        .map(|tip| body(ui, tip.text).size().y)
                        .fold(0.0, f32::max);

                    // The tip's title, and which tip it is.
                    let title = theme::display_galley(ui, tip.title, 17.0, 1.0, palette::GOLD);
                    let count = format!("Tip {} of {}", at + 1, TIPS.len());
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(WIDTH, title.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(rect.min, title, palette::GOLD);
                    ui.painter().text(
                        rect.right_center(),
                        egui::Align2::RIGHT_CENTER,
                        count,
                        egui::FontId::proportional(11.5),
                        palette::PARCHMENT_DIM,
                    );
                    let (rect, _) = ui
                        .allocate_exact_size(egui::vec2(WIDTH, text_height), egui::Sense::hover());
                    ui.painter()
                        .galley(rect.min, body(ui, tip.text), palette::PARCHMENT);

                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let visuals = ui.visuals_mut();
                        visuals.override_text_color = Some(palette::PARCHMENT_DIM);
                        visuals.selection.bg_fill = palette::GOLD_DIM;
                        visuals.widgets.inactive.bg_fill = palette::BUTTON_HOVER;
                        ui.style_mut()
                            .text_styles
                            .insert(egui::TextStyle::Body, egui::FontId::proportional(12.0));
                        ui.checkbox(&mut show, "Show tips at the start of a match");
                    });
                    ui.horizontal(|ui| {
                        previous = theme::atlas_button(ui, "Previous", BUTTON_SIZE, true).clicked();
                        next = theme::atlas_button(ui, "Next", BUTTON_SIZE, true).clicked();
                        let gap = WIDTH - 3.0 * BUTTON_SIZE.x - 2.0 * 6.0;
                        ui.add_space(gap.max(0.0));
                        close =
                            theme::atlas_button_primary(ui, "Close", BUTTON_SIZE, true).clicked();
                    });
                });
            theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
        });

    if show != settings.show_tips {
        settings.show_tips = show;
    }
    if previous || next {
        tips.step(next);
    }
    if close {
        tips.close(&mut settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tip_fits_its_plaque() {
        assert!(!TIPS.is_empty());
        for tip in TIPS {
            assert!(!tip.title.is_empty());
            assert!(tip.title.len() <= 24, "{}", tip.title);
            // A few lines at the plaque's width, not an essay.
            assert!(tip.text.len() <= 330, "{}: {}", tip.title, tip.text.len());
            assert!(!tip.text.contains("  "), "{}", tip.title);
        }
    }

    #[test]
    fn a_match_opens_on_the_tip_after_the_last_one_seen() {
        let mut settings = Settings::default();
        let mut tips = Tips::default();
        tips.offer(&settings);
        assert!(tips.open);
        assert_eq!(tips.at, 0);
        tips.step(true);
        tips.step(true);
        tips.close(&mut settings);
        assert!(!tips.open);
        assert_eq!(settings.next_tip, 3);

        // The next match.
        let mut tips = Tips::default();
        tips.offer(&settings);
        assert_eq!(tips.at, 3);
        // Back past the first goes round to the last, and on past the last
        // to the first.
        let mut tips = Tips::default();
        tips.offer(&Settings::default());
        tips.step(false);
        assert_eq!(tips.at, TIPS.len() - 1);
        tips.close(&mut settings);
        assert_eq!(settings.next_tip, 0);
    }

    #[test]
    fn switched_off_they_stay_shut() {
        let settings = Settings {
            show_tips: false,
            ..Settings::default()
        };
        let mut tips = Tips::default();
        tips.offer(&settings);
        assert!(!tips.open);
        assert!(tips.offered);
    }
}
