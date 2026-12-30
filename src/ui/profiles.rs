use egui::{Color32, RichText, TextEdit, Ui, vec2};
use rust_i18n::t;

use crate::app::DS4UApp;

use super::widgets::{ds_label, ds_pill_button, ds_row, ds_section, ds_value_text};

impl DS4UApp {
    pub(crate) fn render_profiles_section(&mut self, ui: &mut Ui) {
        let c = self.theme.colors.clone();

        let cur_name = self
            .current_profile
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Default".to_string());

        let mut do_create = false;
        let mut switch_to: Option<String> = None;
        let mut delete: Option<String> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ds_section(ui, &c, t!("profiles.active"));
                ds_row(ui, |ui| {
                    ds_label(ui, &cur_name);
                    if ds_pill_button(ui, &c, t!("profiles.save"), false).clicked() {
                        self.sync_profile();
                        self.status_message =
                            t!("profiles.saved_profile_name", name = cur_name).to_string();
                    }
                    ui.add_space(8.0);
                    if ds_pill_button(ui, &c, t!("profiles.reload"), false).clicked()
                        && let Ok(p) = self.profile_manager.load_profile(&cur_name)
                    {
                        self.load_profile(&p);
                        self.status_message = t!("profiles.reloaded_name", name = cur_name).to_string();
                    }
                });

                ds_section(ui, &c, t!("profiles.create"));
                ds_row(ui, |ui| {
                    ds_label(ui, t!("profiles.name"));
                    ui.add(
                        TextEdit::singleline(&mut self.profile_edit_name)
                            .hint_text(t!("profiles.profile_name"))
                            .desired_width(220.0),
                    );
                    ui.add_space(8.0);
                    let enabled = !self.profile_edit_name.trim().is_empty()
                        && !self
                            .profile_manager
                            .profile_exists(self.profile_edit_name.trim());
                    let resp = ds_pill_button(ui, &c, t!("profiles.create"), false);
                    if enabled && resp.clicked() {
                        do_create = true;
                    }
                });

                ds_section(ui, &c, t!("profiles.all_profiles"));
                for p in self.profile_manager.list_profiles() {
                    let selected = p.name == cur_name;
                    let name = p.name.clone();
                    ds_row(ui, |ui| {
                        let lbl = if selected {
                            RichText::new(&name).size(20.0).color(c.accent()).strong()
                        } else {
                            RichText::new(&name)
                                .size(20.0)
                                .color(Color32::from_rgba_unmultiplied(255, 255, 255, 204))
                        };
                        ui.add_sized(
                            vec2(
                                crate::ui::widgets::LBL_WIDTH,
                                crate::ui::widgets::ROW_HEIGHT,
                            ),
                            egui::Label::new(lbl).selectable(false),
                        );

                        if !selected && ds_pill_button(ui, &c, t!("profiles.activate"), false).clicked() {
                            switch_to = Some(name.clone());
                        }
                        if name != "Default" {
                            ui.add_space(8.0);
                            let resp = ds_pill_button(ui, &c, t!("profiles.delete"), false);
                            if resp.clicked() {
                                delete = Some(name.clone());
                            }
                        }
                        let tag = if selected { t!("profiles.active") } else { t!("profiles.saved") };
                        ds_value_text(ui, tag);
                    });
                }
            });

        if do_create {
            let name = self.profile_edit_name.trim().to_string();
            if self.create_profile(&name) {
                self.status_message = t!("profiles.created_profile_name", name = name).to_string();
                self.profile_edit_name.clear();
            } else {
                self.error_message = t!("profiles.failed_to_create_profile").to_string();
            }
        }
        if let Some(name) = switch_to
            && let Ok(p) = self.profile_manager.load_profile(&name)
        {
            self.load_profile(&p);
            self.status_message = t!("profiles.activated_name", name = name).to_string();
        }
        if let Some(name) = delete {
            if self.delete_profile(&name) {
                self.status_message = t!("profiles.deleted_name", name = name).to_string();
            } else {
                self.error_message = t!("profiles.failed_to_delete_name", name = name).to_string();
            }
        }
    }
}
