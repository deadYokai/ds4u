use egui::{Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use rust_i18n::t;

use crate::app::DS4UApp;
use crate::settings::{GameRule, VirtualBackend};
use crate::ui::widgets::{ROW_PAD_X, ds_label, ds_pill_button, ds_row, ds_section};

use super::widgets::{ds_slider_int, ds_toggle, ds_value_text};

impl DS4UApp {
    pub(crate) fn render_settings_section(&mut self, ui: &mut Ui) {
        let c = self.theme.colors.clone();
        let mut settings_changed = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ds_section(ui, &c, t!("settings.theme"));
                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.active"));
                    ui.label(
                        RichText::new(&self.theme.name)
                            .size(20.0)
                            .strong()
                            .color(c.accent()),
                    );
                    ui.add_space(12.0);
                    if ds_pill_button(ui, &c, t!("settings.refresh"), false).clicked() {
                        self.theme_manager.reload();
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                        let themes = self.theme_manager.list_all().to_vec();
                        for t in themes {
                            let selected = t.id == self.theme.id;
                            let tc = t.colors.clone();

                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(180.0, 90.0), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(
                                rect,
                                4.0,
                                Color32::from_rgb(tc.panel_bg[0], tc.panel_bg[1], tc.panel_bg[2]),
                            );
                            let stroke_col = if selected {
                                c.accent()
                            } else if resp.hovered() {
                                crate::ui::widgets::accent_alpha(&c, 180)
                            } else {
                                crate::ui::widgets::sep_color(&c)
                            };
                            p.rect_stroke(
                                rect,
                                4.0,
                                Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, stroke_col),
                                StrokeKind::Inside,
                            );
                            for (i, col) in [tc.accent, tc.success, tc.error].iter().enumerate() {
                                let s = egui::Rect::from_min_size(
                                    egui::pos2(
                                        rect.min.x + 12.0 + i as f32 * 22.0,
                                        rect.min.y + 12.0,
                                    ),
                                    vec2(18.0, 18.0),
                                );
                                p.rect_filled(s, 3.0, Color32::from_rgb(col[0], col[1], col[2]));
                            }
                            p.text(
                                egui::pos2(rect.min.x + 12.0, rect.max.y - 14.0),
                                egui::Align2::LEFT_BOTTOM,
                                &t.name,
                                egui::FontId::proportional(16.0),
                                Color32::from_rgb(tc.text[0], tc.text[1], tc.text[2]),
                            );

                            if resp.clicked() && !selected {
                                self.settings.theme_id = t.id.clone();
                                self.theme = t.clone();
                                self.settings_manager.save(&self.settings);
                            }
                        }
                    });
                });

                let current = self.settings.language.clone();
                let mut chosen: Option<String> = None;
                ds_section(ui, &c, t!("settings.language"));
                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.language"));
                    let shown = if current.is_empty() {
                        t!("settings.language_auto").to_string()
                    } else {
                        crate::locale::locales()
                            .iter()
                            .find(|(c, _)| *c == current)
                            .map(|(_, n)| n.clone())
                            .unwrap_or(current.clone())
                    };
                    egui::ComboBox::from_id_salt("language")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(current.is_empty(), t!("settings.language_auto"))
                                .clicked()
                            {
                                chosen = Some(String::new());
                            }
                            for (code, name) in crate::locale::locales() {
                                if ui.selectable_label(current == *code, name).clicked() {
                                    chosen = Some(code.clone());
                                }
                            }
                        });
                });
                if let Some(l) = chosen {
                    self.settings.language = l;
                    crate::locale::apply(&self.settings.language);
                    settings_changed = true;
                }

                ds_section(ui, &c, t!("settings.daemon"));

                let alive = self.daemon_alive();
                let via = self.using_daemon();

                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.status"));
                    let (txt, col) = if alive {
                        (t!("settings.running"), c.success())
                    } else {
                        (t!("settings.not_running"), c.error())
                    };
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, col);
                    ui.add_space(8.0);
                    ui.label(RichText::new(txt).size(18.0).color(col));
                    ui.add_space(16.0);
                    if alive {
                        if ds_pill_button(ui, &c, t!("settings.stop"), false).clicked() {
                            self.stop_daemon_process();
                        }
                    } else if ds_pill_button(ui, &c, t!("settings.start"), false).clicked() {
                        self.start_daemon_process();
                    }
                    ui.add_space(6.0);
                    if ds_pill_button(ui, &c, t!("settings.refresh"), false).clicked() {
                        self.refresh_daemon_state();
                    }
                });

                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.connection"));
                    let (txt, col) = if via {
                        (t!("settings.daemon"), c.accent())
                    } else {
                        (t!("settings.app"), c.warning())
                    };
                    ui.label(RichText::new(txt).size(18.0).strong().color(col));
                    ui.add_space(16.0);
                    if alive {
                        if via {
                            if ds_pill_button(ui, &c, t!("settings.use_app"), false).clicked() {
                                self.detach_daemon();
                            }
                        } else if ds_pill_button(ui, &c, t!("settings.use_daemon"), false).clicked()
                        {
                            self.attach_daemon();
                        }
                    }
                });

                ds_section(ui, &c, t!("settings.virtual_controller"));
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new(t!("settings.applies_when_the_controller_reconnects"))
                            .size(13.0)
                            .italics()
                            .color(c.text_dim()),
                    );
                });
                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.backend"));
                    ui.horizontal_wrapped(|ui| {
                        for (b, label) in [
                            (VirtualBackend::Uinput, t!("settings.compatible_uinput")),
                            (
                                VirtualBackend::Uhid,
                                t!("settings.full_dualsense_uhid_experimental"),
                            ),
                        ] {
                            let active = self.settings.virtual_backend == b;
                            if ds_pill_button(ui, &c, label, active).clicked() && !active {
                                self.settings.virtual_backend = b;
                                settings_changed = true;
                            }
                        }
                    });
                });

                ds_section(ui, &c, t!("settings.automation"));
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new(t!("settings.runs_in_the_ds4u_daemon"))
                            .size(13.0)
                            .italics()
                            .color(c.text_dim()),
                    );
                });

                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.shortcuts"));
                    if ds_toggle(ui, &c, &mut self.settings.shortcuts).changed() {
                        settings_changed = true;
                    }
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(t!("settings.ps_d_pad_left_right"))
                            .size(13.0)
                            .color(c.text_dim()),
                    );
                });

                let mut low = self.settings.low_battery_percent as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.low_battery"));
                    if ds_slider_int(ui, &c, &mut low, 0..=50).changed() {
                        self.settings.low_battery_percent = low as u8;
                        settings_changed = true;
                    }
                    ds_value_text(
                        ui,
                        &if low == 0 {
                            t!("settings.off").to_string()
                        } else {
                            format!("{low}%")
                        },
                    );
                });

                let mut idle = self.settings.idle_poweroff_minutes as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, t!("settings.idle_power_off"));
                    if ds_slider_int(ui, &c, &mut idle, 0..=60).changed() {
                        self.settings.idle_poweroff_minutes = idle as u32;
                        settings_changed = true;
                    }
                    ds_value_text(
                        ui,
                        &if idle == 0 {
                            t!("settings.off").to_string()
                        } else {
                            t!("settings.amount_min", amount = idle).to_string()
                        },
                    );
                });

                ds_section(ui, &c, t!("settings.game_profiles"));
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new(t!("settings.the_first_rule_whose_process"))
                            .size(13.0)
                            .italics()
                            .color(c.text_dim()),
                    );
                });

                let profile_names: Vec<String> = self
                    .profile_manager
                    .list_profiles()
                    .into_iter()
                    .map(|p| p.name)
                    .collect();
                let mut remove: Option<usize> = None;
                for (i, rule) in self.settings.game_rules.iter_mut().enumerate() {
                    ds_row(ui, |ui| {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut rule.process)
                                    .hint_text("eldenring.exe")
                                    .desired_width(220.0),
                            )
                            .changed()
                        {
                            settings_changed = true;
                        }
                        let shown = if rule.profile.is_empty() {
                            t!("settings.game_profile").to_string()
                        } else {
                            rule.profile.clone()
                        };
                        egui::ComboBox::from_id_salt(("game_rule", i))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for n in &profile_names {
                                    if ui
                                        .selectable_value(&mut rule.profile, n.clone(), n.as_str())
                                        .changed()
                                    {
                                        settings_changed = true;
                                    }
                                }
                            });
                        if ds_pill_button(ui, &c, t!("settings.remove"), false).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    self.settings.game_rules.remove(i);
                    settings_changed = true;
                }
                ds_row(ui, |ui| {
                    if ds_pill_button(ui, &c, t!("settings.add_rule"), false).clicked() {
                        self.settings.game_rules.push(GameRule {
                            process: String::new(),
                            profile: String::new(),
                        });
                        settings_changed = true;
                    }
                });
            });

        if settings_changed {
            self.settings_manager.save(&self.settings);
        }
    }
}
