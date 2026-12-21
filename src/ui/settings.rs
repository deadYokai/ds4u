use egui::{Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2};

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
                ds_section(ui, &c, "Theme");
                ds_row(ui, |ui| {
                    ds_label(ui, "Active");
                    ui.label(
                        RichText::new(&self.theme.name)
                            .size(20.0)
                            .strong()
                            .color(c.accent()),
                    );
                    ui.add_space(12.0);
                    if ds_pill_button(ui, &c, "Refresh", false).clicked() {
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

                ds_section(ui, &c, "Daemon");

                let alive = self.daemon_alive();
                let via = self.using_daemon();

                ds_row(ui, |ui| {
                    ds_label(ui, "Status");
                    let (txt, col) = if alive {
                        ("Running", c.success())
                    } else {
                        ("Not running", c.error())
                    };
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, col);
                    ui.add_space(8.0);
                    ui.label(RichText::new(txt).size(18.0).color(col));
                    ui.add_space(16.0);
                    if alive {
                        if ds_pill_button(ui, &c, "Stop", false).clicked() {
                            self.stop_daemon_process();
                        }
                    } else if ds_pill_button(ui, &c, "Start", false).clicked() {
                        self.start_daemon_process();
                    }
                    ui.add_space(6.0);
                    if ds_pill_button(ui, &c, "Refresh", false).clicked() {
                        self.refresh_daemon_state();
                    }
                });

                ds_row(ui, |ui| {
                    ds_label(ui, "Connection");
                    let (txt, col) = if via {
                        ("Via daemon", c.accent())
                    } else {
                        ("Direct", c.warning())
                    };
                    ui.label(RichText::new(txt).size(18.0).strong().color(col));
                    ui.add_space(16.0);
                    if alive {
                        if via {
                            if ds_pill_button(ui, &c, "Use direct", false).clicked() {
                                self.detach_daemon();
                            }
                        } else if ds_pill_button(ui, &c, "Use daemon", false).clicked() {
                            self.attach_daemon();
                        }
                    }
                });

                ds_section(ui, &c, "Virtual controller");
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new(
                            "Applies when the controller reconnects. UHID needs access to /dev/uhid.",
                        )
                        .size(13.0)
                        .italics()
                        .color(c.text_dim()),
                    );
                });
                ds_row(ui, |ui| {
                    ds_label(ui, "Backend");
                    ui.horizontal_wrapped(|ui| {
                        for (b, label) in [
                            (VirtualBackend::Uinput, "Compatible (uinput)"),
                            (VirtualBackend::Uhid, "Full DualSense (UHID, experimental)"),
                        ] {
                            let active = self.settings.virtual_backend == b;
                            if ds_pill_button(ui, &c, label, active).clicked() && !active {
                                self.settings.virtual_backend = b;
                                settings_changed = true;
                            }
                        }
                    });
                });

                ds_section(ui, &c, "Automation");
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new("Runs in the ds4u daemon.")
                            .size(13.0)
                            .italics()
                            .color(c.text_dim()),
                    );
                });

                ds_row(ui, |ui| {
                    ds_label(ui, "Shortcuts");
                    if ds_toggle(ui, &c, &mut self.settings.shortcuts).changed() {
                        settings_changed = true;
                    }
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("PS + D-pad left/right: profile. Hold PS + Options: power off.")
                            .size(13.0)
                            .color(c.text_dim()),
                    );
                });

                let mut low = self.settings.low_battery_percent as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, "Low battery");
                    if ds_slider_int(ui, &c, &mut low, 0..=50).changed() {
                        self.settings.low_battery_percent = low as u8;
                        settings_changed = true;
                    }
                    ds_value_text(
                        ui,
                        &if low == 0 {
                            "Off".to_string()
                        } else {
                            format!("{low}%")
                        },
                    );
                });

                let mut idle = self.settings.idle_poweroff_minutes as i32;
                ds_row(ui, |ui| {
                    ds_label(ui, "Idle power-off");
                    if ds_slider_int(ui, &c, &mut idle, 0..=60).changed() {
                        self.settings.idle_poweroff_minutes = idle as u32;
                        settings_changed = true;
                    }
                    ds_value_text(
                        ui,
                        &if idle == 0 {
                            "Off".to_string()
                        } else {
                            format!("{idle} min")
                        },
                    );
                });

                ds_section(ui, &c, "Game profiles");
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD_X);
                    ui.label(
                        RichText::new(
                            "The first rule whose process is running wins. A * at either end is a wildcard.",
                        )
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
                            "Profile".to_string()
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
                        if ds_pill_button(ui, &c, "Remove", false).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    self.settings.game_rules.remove(i);
                    settings_changed = true;
                }
                ds_row(ui, |ui| {
                    if ds_pill_button(ui, &c, "Add rule", false).clicked() {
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
