use std::sync::LazyLock;

use egui::{RichText, Ui, vec2};
use rust_i18n::t;

use crate::app::DS4UApp;
use crate::common::TriggerMode;
use crate::profiles::{TriggerConfig, TriggerPreset};
use crate::ui::widgets::{ds_label, ds_row, ds_slider_int, ds_value_text};

use super::widgets::{ds_pill_button, ds_section};

const ALL_MODES: &[TriggerMode] = &[
    TriggerMode::Off,
    TriggerMode::Feedback,
    TriggerMode::Weapon,
    TriggerMode::Bow,
    TriggerMode::Galloping,
    TriggerMode::Vibration,
    TriggerMode::Machine,
    TriggerMode::Custom,
];

fn mode_label(m: &TriggerMode) -> String {
    match m {
        TriggerMode::Off => t!("triggers.off").to_string(),
        TriggerMode::Feedback => t!("triggers.feedback").to_string(),
        TriggerMode::Weapon => t!("triggers.weapon").to_string(),
        TriggerMode::Bow => t!("triggers.bow").to_string(),
        TriggerMode::Galloping => t!("triggers.galloping").to_string(),
        TriggerMode::Vibration => t!("triggers.vibration").to_string(),
        TriggerMode::Machine => t!("triggers.machine").to_string(),
        TriggerMode::Custom => t!("triggers.custom").to_string(),
    }
}

const RAW_MODES: LazyLock<Vec<(String, u8)>> = LazyLock::new(|| {
    vec![
        (t!("triggers.rigid").to_string(), 0x01),
        (t!("triggers.rigid_a").to_string(), 0x21),
        (t!("triggers.rigid_b").to_string(), 0x05),
        (t!("triggers.rigid_ab").to_string(), 0x25),
        (t!("triggers.pulse").to_string(), 0x02),
        (t!("triggers.pulse_a").to_string(), 0x22),
        (t!("triggers.pulse_b").to_string(), 0x06),
        (t!("triggers.pulse_ab").to_string(), 0x26),
        (t!("triggers.machine").to_string(), 0x27),
        (t!("triggers.limited_feedback").to_string(), 0x11),
        (t!("triggers.limited_weapon").to_string(), 0x12),
    ]
});

fn custom_param_label(mode: u8, i: usize) -> String {
    let hint = match (mode, i) {
        (0x01, 0) | (0x02, 0) | (0x06, 2) => Some("Start"),
        (0x01, 1) | (0x02, 2) => Some("Force"),
        (0x02, 1) => Some("End"),
        (0x06, 0) => Some("Frequency"),
        (0x06, 1) => Some("Amplitude"),
        _ => None,
    };
    hint.map_or_else(|| format!("Byte {}", i + 1), |h| h.to_string())
}

impl DS4UApp {
    fn render_trigger_panel(
        ui: &mut Ui,
        c: &crate::theme::ThemeColors,
        label: impl Into<String>,
        cfg: &mut TriggerConfig,
    ) -> bool {
        let mut changed = false;

        ds_section(ui, c, label);

        ds_row(ui, |ui| {
            ds_label(ui, t!("triggers.presets"));
            ui.horizontal_wrapped(|ui| {
                for p in TriggerPreset::ALL {
                    if ds_pill_button(ui, c, p.label(), false).clicked() {
                        cfg.apply_preset(p);
                        changed = true;
                    }
                }
            });
        });

        ds_row(ui, |ui| {
            ds_label(ui, t!("triggers.mode"));
            ui.horizontal_wrapped(|ui| {
                for m in ALL_MODES {
                    let active = std::mem::discriminant(&cfg.mode) == std::mem::discriminant(m);
                    if ds_pill_button(ui, c, mode_label(m), active).clicked() && !active {
                        cfg.mode = m.clone();
                        changed = true;
                    }
                }
            });
        });

        match cfg.mode {
            TriggerMode::Off => {
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.status"));
                    ui.label(
                        RichText::new(t!("triggers.effect_disabled"))
                            .size(18.0)
                            .italics()
                            .color(c.text_dim()),
                    );
                });
            }
            TriggerMode::Feedback => {
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut g = cfg.strength as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.start"));
                    if ds_slider_int(ui, c, &mut s, 0..=9).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.end"));
                    if ds_slider_int(ui, c, &mut e, 0..=9).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.strength"));
                    if ds_slider_int(ui, c, &mut g, 1..=8).changed() {
                        cfg.strength = g as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &g.to_string());
                });
            }
            TriggerMode::Weapon => {
                let lo = cfg.start as i32 + 1;
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut g = cfg.strength as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.pre_pull"));
                    if ds_slider_int(ui, c, &mut s, 2..=7).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.break"));
                    if ds_slider_int(ui, c, &mut e, lo..=8).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.strength"));
                    if ds_slider_int(ui, c, &mut g, 1..=8).changed() {
                        cfg.strength = g as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &g.to_string());
                });
            }
            TriggerMode::Bow => {
                let lo = cfg.start as i32 + 1;
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut g = cfg.strength as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.start"));
                    if ds_slider_int(ui, c, &mut s, 0..=7).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.snap"));
                    if ds_slider_int(ui, c, &mut e, lo..=8).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.force"));
                    if ds_slider_int(ui, c, &mut g, 1..=8).changed() {
                        cfg.strength = g as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &g.to_string());
                });
                let mut sn = cfg.snap.unwrap_or(cfg.strength) as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.snap_force"));
                    if ds_slider_int(ui, c, &mut sn, 1..=8).changed() {
                        cfg.snap = Some(sn as u8);
                        changed = true;
                    }
                    ds_value_text(ui, &sn.to_string());
                });
            }
            TriggerMode::Galloping => {
                let lo = cfg.start as i32 + 1;
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut f = cfg.frequency as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.start"));
                    if ds_slider_int(ui, c, &mut s, 0..=8).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.end"));
                    if ds_slider_int(ui, c, &mut e, lo..=9).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                let mut ff = cfg
                    .first_foot
                    .unwrap_or_else(|| cfg.strength.saturating_sub(1))
                    .min(6) as i32;
                let mut sf = cfg
                    .second_foot
                    .unwrap_or(ff as u8 + 1)
                    .clamp(ff as u8 + 1, 7) as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.first_foot"));
                    if ds_slider_int(ui, c, &mut ff, 0..=6).changed() {
                        cfg.first_foot = Some(ff as u8);
                        changed = true;
                    }
                    ds_value_text(ui, &ff.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.second_foot"));
                    if ds_slider_int(ui, c, &mut sf, (ff + 1)..=7).changed() {
                        cfg.second_foot = Some(sf as u8);
                        changed = true;
                    }
                    ds_value_text(ui, &sf.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.frequency"));
                    if ds_slider_int(ui, c, &mut f, 1..=255).changed() {
                        cfg.frequency = f as u8;
                        changed = true;
                    }
                    ds_value_text(ui, t!("triggers.freq_hz", freq = f));
                });
            }
            TriggerMode::Machine => {
                let lo = cfg.start as i32 + 1;
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut g = cfg.strength as i32;
                let mut f = cfg.frequency as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.start"));
                    if ds_slider_int(ui, c, &mut s, 0..=8).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.end"));
                    if ds_slider_int(ui, c, &mut e, lo..=9).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.amplitude"));
                    if ds_slider_int(ui, c, &mut g, 1..=8).changed() {
                        cfg.strength = g as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &g.to_string());
                });
                let mut gb = cfg.strength_b.unwrap_or(cfg.strength) as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.amplitude_b"));
                    if ds_slider_int(ui, c, &mut gb, 1..=8).changed() {
                        cfg.strength_b = Some(gb as u8);
                        changed = true;
                    }
                    ds_value_text(ui, &gb.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.frequency"));
                    if ds_slider_int(ui, c, &mut f, 1..=255).changed() {
                        cfg.frequency = f as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &format!("{} Hz", f));
                });
                let mut pe = cfg.period as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.period"));
                    if ds_slider_int(ui, c, &mut pe, 0..=255).changed() {
                        cfg.period = pe as u8;
                        changed = true;
                    }
                    ds_value_text(ui, t!("triggers.per_s", per = (pe as f32 / 10.0) : {:.1}));
                });
            }
            TriggerMode::Vibration => {
                let lo = cfg.start as i32 + 1;
                let mut s = cfg.start as i32;
                let mut e = cfg.end as i32;
                let mut g = cfg.strength as i32;
                let mut f = cfg.frequency as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.start"));
                    if ds_slider_int(ui, c, &mut s, 0..=8).changed() {
                        cfg.start = s as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &s.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.end"));
                    if ds_slider_int(ui, c, &mut e, lo..=9).changed() {
                        cfg.end = e as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &e.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.amplitude"));
                    if ds_slider_int(ui, c, &mut g, 1..=8).changed() {
                        cfg.strength = g as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &g.to_string());
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.frequency"));
                    if ds_slider_int(ui, c, &mut f, 1..=255).changed() {
                        cfg.frequency = f as u8;
                        changed = true;
                    }
                    ds_value_text(ui, t!("triggers.freq_hz", freq = f));
                });
            }
            TriggerMode::Custom => {
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.raw_mode"));
                    ui.horizontal_wrapped(|ui| {
                        for (label, byte) in RAW_MODES.iter() {
                            let active = cfg.custom_mode == *byte;
                            if ds_pill_button(ui, c, label, active).clicked() && !active {
                                cfg.custom_mode = *byte;
                                changed = true;
                            }
                        }
                    });
                });
                let mut mode_byte = cfg.custom_mode.min(0xFB) as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.mode_byte"));
                    if ds_slider_int(ui, c, &mut mode_byte, 0..=0xFB).changed() {
                        cfg.custom_mode = mode_byte as u8;
                        changed = true;
                    }
                    ds_value_text(ui, &format!("{:#04x}", mode_byte));
                });
                for i in 0..10 {
                    let mut v = cfg.custom[i] as i32;
                    ds_row(ui, |ui| {
                        ds_label(ui, &custom_param_label(cfg.custom_mode, i));
                        if ds_slider_int(ui, c, &mut v, 0..=255).changed() {
                            cfg.custom[i] = v as u8;
                            changed = true;
                        }
                        ds_value_text(ui, &format!("{:#04x}", v));
                    });
                }
            }
        }

        ds_section(ui, c, t!("triggers.deadband"));
        let lo = cfg.deadband.release as i32 + 1;
        let mut rel = cfg.deadband.release as i32;
        let mut full = cfg.deadband.full_stroke as i32;
        ds_row(ui, |ui| {
            ds_label(ui, t!("triggers.release"));
            if ds_slider_int(ui, c, &mut rel, 0..=254).changed() {
                cfg.deadband.release = rel as u8;
                changed = true;
            }
            ds_value_text(ui, &rel.to_string());
        });
        ds_row(ui, |ui| {
            ds_label(ui, t!("triggers.full"));
            if ds_slider_int(ui, c, &mut full, lo..=255).changed() {
                cfg.deadband.full_stroke = full as u8;
                changed = true;
            }
            ds_value_text(ui, &full.to_string());
        });

        changed
    }

    pub(crate) fn render_triggers_section(&mut self, ui: &mut Ui) {
        let c = self.theme.colors.clone();
        let mut left_changed = false;
        let mut right_changed = false;

        let (mut l, mut r) = (self.triggers.left.clone(), self.triggers.right.clone());

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total = ui.available_width();
                let gutter = 16.0;
                let col_w = ((total - gutter) * 0.5).max(160.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    let left = ui
                        .allocate_ui_with_layout(
                            vec2(col_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                left_changed = Self::render_trigger_panel(
                                    ui,
                                    &c,
                                    t!("triggers.l2_left_trigger"),
                                    &mut l,
                                );
                            },
                        )
                        .response
                        .rect;

                    ui.add_space(gutter);

                    let right = ui
                        .allocate_ui_with_layout(
                            vec2(col_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                right_changed = Self::render_trigger_panel(
                                    ui,
                                    &c,
                                    t!("triggers.r2_right_trigger"),
                                    &mut r,
                                );
                            },
                        )
                        .response
                        .rect;

                    let sep_x = (left.max.x + right.min.x) * 0.5;
                    let max_y = left.max.y.max(right.max.y);
                    ui.painter().line_segment(
                        [egui::pos2(sep_x, left.min.y), egui::pos2(sep_x, max_y)],
                        egui::Stroke::new(1.0_f32, crate::ui::widgets::sep_color(&c)),
                    );
                });

                ds_section(ui, &c, t!("triggers.actions"));
                ds_row(ui, |ui| {
                    ds_label(ui, t!("triggers.reset"));
                    if ds_pill_button(ui, &c, t!("triggers.both_triggers_to_off"), false).clicked()
                    {
                        self.triggers.left = TriggerConfig::default();
                        self.triggers.right = TriggerConfig::default();
                        self.apply_triggers();
                        self.apply_input_transform();
                        self.sync_profile();
                    }
                });
            });

        self.triggers.left = l;
        self.triggers.right = r;

        if left_changed || right_changed {
            self.apply_triggers();
            self.apply_input_transform();
            self.sync_profile();
        }
    }
}
