use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use rust_i18n::t;

use super::widgets;
use crate::app::DS4UApp;
use crate::common::DSE_PID;
use crate::state::Section;
use crate::ui::widgets::{accent_alpha, sep_color};

static NAV: std::sync::LazyLock<Vec<(Section, String)>> = std::sync::LazyLock::new(|| {
    vec![
        (Section::Inputs, t!("sidebar.inputs").to_string()),
        (Section::Buttons, t!("sidebar.mapping").to_string()),
        (Section::Sticks, t!("sidebar.sticks").to_string()),
        (Section::Triggers, t!("sidebar.triggers").to_string()),
        (Section::Haptics, t!("sidebar.haptics").to_string()),
        (Section::Gyroscope, t!("sidebar.motion").to_string()),
        (Section::Touchpad, t!("sidebar.touchpad").to_string()),
        (Section::Lightbar, t!("sidebar.lightbar").to_string()),
        (Section::Audio, t!("sidebar.audio").to_string()),
        (Section::Profiles, t!("sidebar.profiles").to_string()),
        (Section::Advanced, t!("sidebar.advanced").to_string()),
        (Section::Settings, t!("sidebar.settings").to_string()),
    ]
});

impl DS4UApp {
    pub(crate) fn cycle_section(&mut self, dir: i32) {
        let connected = self.is_connected();
        let visible: Vec<Section> = NAV
            .iter()
            .filter(|(s, _)| connected || *s == Section::Settings)
            .map(|(s, _)| *s)
            .collect();
        if visible.len() < 2 {
            return;
        }
        let len = visible.len() as i32;
        let cur = visible
            .iter()
            .position(|s| *s == self.active_section)
            .unwrap_or(0) as i32;
        let next = ((cur + dir) % len + len) % len;
        self.active_section = visible[next as usize];
    }

    fn render_nav_item(&mut self, ui: &mut Ui, label: &str, section: Section) {
        let active = self.active_section == section;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
        let c = &self.theme.colors;
        let p = ui.painter();

        if active {
            p.rect_filled(rect, 0.0, widgets::accent_alpha(c, 84));
            p.rect_filled(
                Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                0.0,
                c.accent(),
            );
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, widgets::hovered_alpha(c, 32));
        }

        p.rect_filled(
            Rect::from_min_size(pos2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );

        let (color, weight) = if active {
            (Color32::WHITE, true)
        } else if resp.hovered() {
            (Color32::from_rgba_unmultiplied(255, 255, 255, 178), false)
        } else {
            (Color32::from_rgba_unmultiplied(255, 255, 255, 102), false)
        };
        let mut rt = RichText::new(label).size(20.0).color(color);
        if weight {
            rt = rt.strong();
        }
        p.text(
            pos2(rect.min.x + 20.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(20.0),
            color,
        );
        let _ = rt;

        if resp.clicked() {
            self.active_section = section;
        }
    }

    pub(crate) fn render_statusbar(&mut self, ui: &mut Ui) {
        let c = self.theme.colors.clone();
        ui.horizontal_centered(|ui| {
            let prof = self
                .current_profile
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Default".into());
            let which = if self.devices.len() > 1 {
                let n = self
                    .devices
                    .iter()
                    .find(|d| Some(&d.id) == self.selected_device.as_ref())
                    .map(|d| d.index + 1)
                    .unwrap_or(1);
                format!(" // #{n}")
            } else {
                String::new()
            };
            ui.label(
                RichText::new(format!("DS4U // {}{}", prof, which))
                    .size(15.0)
                    .color(Color32::from_rgba_unmultiplied(255, 255, 255, 115)),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(bat) = self.battery_info.clone() {
                    ui.label(
                        RichText::new(format!("{}%", bat.capacity))
                            .size(15.0)
                            .color(Color32::from_rgba_unmultiplied(255, 255, 255, 153)),
                    );
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 14.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_stroke(
                        r,
                        CornerRadius::same(2),
                        Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 102)),
                        StrokeKind::Inside,
                    );
                    let fill_w = (bat.capacity as f32 / 100.0).clamp(0.05, 1.0) * 24.0;
                    p.rect_filled(
                        Rect::from_min_size(r.min + vec2(3.0, 2.5), vec2(fill_w, 9.0)),
                        CornerRadius::same(1),
                        c.accent(),
                    );
                    p.rect_filled(
                        Rect::from_min_size(pos2(r.max.x, r.min.y + 4.0), vec2(3.0, 6.0)),
                        CornerRadius::same(1),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 80),
                    );
                    ui.add_space(26.0);
                }
                let connected = self.is_connected();
                let via_daemon = self.using_daemon();
                ui.label(
                    RichText::new(if connected {
                        t!("sidebar.connected")
                    } else {
                        t!("sidebar.searching")
                    })
                    .size(15.0)
                    .color(Color32::from_rgba_unmultiplied(255, 255, 255, 153)),
                );
                let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                let col = if connected { c.success() } else { c.warning() };
                ui.painter().circle_filled(dot.center(), 4.0, col);
                if connected && !via_daemon {
                    ui.add_space(8.0);
                    let label = t!("sidebar.app").to_string();
                    let pad = vec2(8.0, 3.0);
                    let galley = ui.painter().layout_no_wrap(
                        label.clone(),
                        egui::FontId::proportional(11.0),
                        c.warning(),
                    );
                    let size = galley.size() + pad * 2.0;
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let p = ui.painter();
                    p.rect_stroke(
                        rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0_f32, c.warning()),
                        StrokeKind::Inside,
                    );
                    p.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(11.0),
                        c.warning(),
                    );
                }
            });
        });
    }

    pub(crate) fn render_header(&mut self, ui: &mut Ui) {
        let title = match self.active_section {
            Section::Inputs => t!("sidebar.controller_inputs"),
            Section::Buttons => t!("sidebar.button_mapping"),
            Section::Sticks => t!("sidebar.analog_sticks"),
            Section::Triggers => t!("sidebar.adaptive_triggers"),
            Section::Haptics => t!("sidebar.haptics_vibration"),
            Section::Gyroscope => t!("sidebar.motion_gyro"),
            Section::Touchpad => t!("sidebar.touchpad"),
            Section::Lightbar => t!("sidebar.lightbar_leds"),
            Section::Audio => t!("sidebar.audio"),
            Section::Profiles => t!("sidebar.profiles"),
            Section::Advanced => t!("sidebar.advanced"),
            Section::Settings => t!("sidebar.settings"),
        };
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(title).size(22.0).strong());
        });
    }

    fn render_title(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let c = &self.theme.colors;
        let p = ui.painter();
        p.rect_filled(
            Rect::from_min_size(pos2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            sep_color(c),
        );
        p.text(
            pos2(rect.min.x + 20.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "DS4U",
            egui::FontId::proportional(20.0),
            c.accent(),
        );
        let flag = Rect::from_min_size(
            pos2(rect.min.x + 86.0, rect.center().y - 6.0),
            vec2(20.0, 12.0),
        );
        p.rect_filled(
            Rect::from_min_max(flag.min, pos2(flag.max.x, flag.center().y)),
            0.0,
            Color32::from_rgb(0, 87, 183),
        );
        p.rect_filled(
            Rect::from_min_max(pos2(flag.min.x, flag.center().y), flag.max),
            0.0,
            Color32::from_rgb(255, 221, 0),
        );
    }

    pub(crate) fn render_sidebar(&mut self, ui: &mut Ui) {
        self.render_title(ui);

        let connected = self.is_connected();
        if connected {
            self.render_device_picker(ui);
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (sec, label) in NAV.iter() {
                    if !connected && *sec != Section::Settings {
                        continue;
                    }
                    self.render_nav_item(ui, label, *sec);
                }

                ui.add_space(32.0);

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(12.0);

                    if !self.error_message.is_empty() {
                        ui.label(
                            RichText::new(&self.error_message)
                                .size(11.0)
                                .color(self.theme.colors.error()),
                        );
                    }

                    if !self.status_message.is_empty() {
                        ui.label(
                            RichText::new(&self.status_message)
                                .size(11.0)
                                .color(self.theme.colors.success()),
                        );
                    }
                    ui.add_space(8.0);
                });
            });
        let _ = accent_alpha;
    }

    fn render_device_picker(&mut self, ui: &mut Ui) {
        if self.devices.len() < 2 {
            return;
        }
        let mut pick: Option<String> = None;

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(
                RichText::new(t!("sidebar.controllers"))
                    .size(11.0)
                    .color(Color32::from_rgba_unmultiplied(255, 255, 255, 102)),
            );
        });
        ui.add_space(4.0);

        for d in &self.devices {
            let active = self.selected_device.as_deref() == Some(d.id.as_str());
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
            let c = &self.theme.colors;
            let p = ui.painter();

            if active {
                p.rect_filled(rect, 0.0, widgets::accent_alpha(c, 84));
                p.rect_filled(
                    Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                    0.0,
                    c.accent(),
                );
            } else if resp.hovered() {
                p.rect_filled(rect, 0.0, widgets::hovered_alpha(c, 32));
            }

            let model = if d.product_id == DSE_PID {
                "DualSense Edge"
            } else {
                "DualSense"
            };
            let link = if d.is_bt { "Bluetooth" } else { "USB" };
            let sub = match &d.battery {
                Some(b) => format!("{} | {}%", link, b.capacity),
                None => link.to_string(),
            };
            let title_col = if active {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 178)
            };
            p.text(
                pos2(rect.min.x + 20.0, rect.min.y + 15.0),
                egui::Align2::LEFT_CENTER,
                format!("{} {}", model, d.index + 1),
                egui::FontId::proportional(15.0),
                title_col,
            );
            p.text(
                pos2(rect.min.x + 20.0, rect.min.y + 32.0),
                egui::Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional(11.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 115),
            );

            if resp.clicked() && !active {
                pick = Some(d.id.clone());
            }
        }
        ui.add_space(6.0);

        if let Some(id) = pick {
            self.switch_device(&id);
        }
    }
}
