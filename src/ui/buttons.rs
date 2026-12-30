use egui::{RichText, Ui};
use rust_i18n::t;

use crate::app::DS4UApp;
use crate::inputs::Button;
use crate::ui::widgets::{ds_label, ds_pill_button, ds_row, ds_section, ds_toggle};

fn button_label(b: &Button) -> &'static str {
    match b {
        Button::Square => "Square",
        Button::Cross => "Cross",
        Button::Circle => "Circle",
        Button::Triangle => "Triangle",
        Button::L1 => "L1",
        Button::R1 => "R1",
        Button::L2 => "L2",
        Button::R2 => "R2",
        Button::L3 => "L3 (stick click)",
        Button::R3 => "R3 (stick click)",
        Button::Create => "Create",
        Button::Options => "Options",
        Button::PS => "PS",
        Button::Touchpad => "Touchpad click",
        Button::Mute => "Mute",
        Button::LeftPaddle => "Left paddle (Edge)",
        Button::RightPaddle => "Right paddle (Edge)",
        Button::FnLeft => "Left Fn (Edge)",
        Button::FnRight => "Right Fn (Edge)",
        Button::DPadUp => "D-Pad Up",
        Button::DPadRight => "D-Pad Right",
        Button::DPadDown => "D-Pad Down",
        Button::DPadLeft => "D-Pad Left",
    }
}

const ALL_BUTTONS: &[Button] = &[
    Button::Square,
    Button::Cross,
    Button::Circle,
    Button::Triangle,
    Button::L1,
    Button::R1,
    Button::L2,
    Button::R2,
    Button::L3,
    Button::R3,
    Button::Create,
    Button::Options,
    Button::PS,
    Button::Touchpad,
    Button::Mute,
    Button::LeftPaddle,
    Button::RightPaddle,
    Button::FnLeft,
    Button::FnRight,
    Button::DPadUp,
    Button::DPadRight,
    Button::DPadDown,
    Button::DPadLeft,
];

const EDGE: &[Button] = &[
    Button::LeftPaddle,
    Button::RightPaddle,
    Button::FnLeft,
    Button::FnRight,
];

const FACE: &[Button] = &[
    Button::Triangle,
    Button::Circle,
    Button::Cross,
    Button::Square,
];
const SHOULDERS: &[Button] = &[Button::L1, Button::R1, Button::L2, Button::R2];
const STICK_CLICKS: &[Button] = &[Button::L3, Button::R3];
const DPAD: &[Button] = &[
    Button::DPadUp,
    Button::DPadRight,
    Button::DPadDown,
    Button::DPadLeft,
];
const SYSTEM: &[Button] = &[
    Button::Create,
    Button::Options,
    Button::PS,
    Button::Touchpad,
    Button::Mute,
];

static GROUPS: std::sync::LazyLock<Vec<(String, &[Button])>> = std::sync::LazyLock::new(|| {
    vec![
        (t!("buttons.face_buttons").to_string(), FACE),
        (t!("buttons.shoulders_triggers").to_string(), SHOULDERS),
        (t!("buttons.stick_clicks").to_string(), STICK_CLICKS),
        (t!("buttons.d_pad").to_string(), DPAD),
        (t!("buttons.system").to_string(), SYSTEM),
        (t!("buttons.edge_back_paddles_fn").to_string(), EDGE),
    ]
});

impl DS4UApp {
    fn remap_combo(ui: &mut Ui, id_source: String, current: &mut Button) -> bool {
        let mut changed = false;
        egui::ComboBox::from_id_salt(id_source)
            .selected_text(button_label(current))
            .width(170.0)
            .show_ui(ui, |ui| {
                for b in ALL_BUTTONS {
                    if ui
                        .selectable_value(current, b.clone(), button_label(b))
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        changed
    }

    pub(crate) fn render_buttons_section(&mut self, ui: &mut Ui) {
        let c = self.theme.colors.clone();
        let mut changed = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(crate::ui::widgets::ROW_PAD_X);
                    ui.label(
                        RichText::new(t!(
                            "buttons.remap_any_physical_button_to"
                        ))
                        .size(13.0)
                        .italics()
                        .color(c.text_dim()),
                    );
                });

                for (title, group) in GROUPS.iter() {
                    ds_section(ui, &c, title);
                    for btn in *group {
                        let mut target = self
                            .button_remap
                            .get(btn)
                            .cloned()
                            .unwrap_or_else(|| btn.clone());
                        let mut enabled = !self.disabled_buttons.contains(btn);
                        let initial_target = target.clone();
                        let initial_enabled = enabled;

                        ds_row(ui, |ui| {
                            ds_label(ui, button_label(btn));
                            ui.add_enabled_ui(enabled, |ui| {
                                Self::remap_combo(
                                    ui,
                                    format!("remap_{}", button_label(btn)),
                                    &mut target,
                                );
                            });
                            ui.add_space(16.0);
                            ds_toggle(ui, &c, &mut enabled);
                        });

                        if target != initial_target {
                            if target == *btn {
                                self.button_remap.remove(btn);
                            } else {
                                self.button_remap.insert(btn.clone(), target);
                            }
                            changed = true;
                        }
                        if enabled != initial_enabled {
                            if enabled {
                                self.disabled_buttons.remove(btn);
                            } else {
                                self.disabled_buttons.insert(btn.clone());
                            }
                            changed = true;
                        }
                    }
                }

                ds_section(ui, &c, t!("buttons.actions"));
                ds_row(ui, |ui| {
                    ds_label(ui, t!("buttons.reset"));
                    if ds_pill_button(ui, &c, t!("buttons.clear_all_remaps_and_disables"), false).clicked()
                    {
                        self.button_remap.clear();
                        self.disabled_buttons.clear();
                        changed = true;
                    }
                });
            });

        if changed {
            self.apply_input_transform();
            self.sync_profile();
        }
    }
}
