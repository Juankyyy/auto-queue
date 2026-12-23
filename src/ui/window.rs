use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use fastframe_shell::{Closed, Held};
use fastframe_tray::Tray;
use fastframe_ui::{Button, Look, Theme};
use lol_auto_queue::{
    APP_NAME,
    data::{DELAY_RANGE, Language, THRESHOLD_RANGE},
    engine::{Command, State},
};

use super::{App, Page, placement};

const BG: egui::Color32 = egui::Color32::from_rgb(13, 17, 23);
const CARD: egui::Color32 = egui::Color32::from_rgb(22, 27, 34);
const GOLD: egui::Color32 = egui::Color32::from_rgb(200, 155, 60);
const CYAN: egui::Color32 = egui::Color32::from_rgb(0, 229, 255);

pub fn viewport(icon: Arc<egui::IconData>) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_icon(icon)
        .with_inner_size([400.0, 465.0])
        .with_min_inner_size([330.0, 310.0])
        .with_decorations(false)
}

pub struct Window {
    app: Held<App>,
}

impl Window {
    pub fn new(app: Held<App>, creation: &eframe::CreationContext<'_>) -> Self {
        let ctx = &creation.egui_ctx;
        ctx.set_theme(egui::Theme::Dark);
        fastframe_ui::set_look(
            ctx,
            Look::studio().with_theme(Theme::cyan()).egui_visuals(true),
        );
        egui_extras::install_image_loaders(ctx);
        fastframe_titlebar::install(ctx);
        if let Some(position) = app.settings.pos
            && let Some(window) = creation.winit_window()
        {
            placement::restore(window, position);
        }
        Self { app }
    }

    fn remember_position(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(window) = frame.winit_window()
            && window.is_minimized() == Some(false)
            && !window.is_maximized()
            && let Ok(position) = window.outer_position()
        {
            let position = Some([position.x, position.y]);
            if self.app.settings.pos != position {
                self.app.settings.pos = position;
                self.app.schedule_save(ctx);
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        let height = 36.0;
        let header =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
        fastframe_titlebar::drag(ui, header);
        ui.allocate_ui_with_layout(
            egui::vec2(
                ui.available_width() - fastframe_titlebar::footprint(ui.ctx(), height).right,
                height,
            ),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(APP_NAME).color(GOLD).strong());
            },
        );
        fastframe_titlebar::controls(
            ui,
            &fastframe_titlebar::Style {
                icon: egui::Color32::WHITE,
                button: CARD,
                header_height: height,
            },
            &fastframe_titlebar::Labels {
                minimize: text.get("Minimize", "Minimizar"),
                maximize: text.get("Maximize", "Maximizar"),
                restore: text.get("Restore", "Restaurar"),
                close: text.get("Close", "Cerrar"),
            },
        );
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        let state = self.app.state;
        let active = state != State::Inactive || self.app.activation.pending();
        egui::Frame::new()
            .fill(CARD)
            .corner_radius(10)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.heading(
                        egui::RichText::new(self.app.state_label()).color(if active {
                            CYAN
                        } else {
                            GOLD
                        }),
                    );
                    if let State::Calibrating { ends_at } = state {
                        let left = ends_at.saturating_duration_since(Instant::now());
                        ui.label(format!("{} s", left.as_secs_f32().ceil()));
                        if !left.is_zero() {
                            ui.ctx().request_repaint_after(Duration::from_millis(250));
                        }
                    }
                    ui.add_space(12.0);
                    ui.add_enabled_ui(self.app.session.is_some(), |ui| {
                        let label = match state {
                            State::Inactive if active => {
                                text.get("Cancel start", "Cancelar activación")
                            }
                            State::Inactive => text.get("Start bot", "Activar bot"),
                            State::Calibrating { .. } => {
                                text.get("Cancel calibration", "Cancelar calibración")
                            }
                            _ => text.get("Stop bot", "Detener bot"),
                        };
                        if ui.add(Button::primary(label)).clicked() {
                            if !active {
                                self.app.request_activation();
                                ui.ctx().request_repaint();
                            } else {
                                self.app.command(Command::Deactivate);
                            }
                        }
                    });
                });
            });
        ui.label(text.get(
            "The app minimizes on start. Keep the League client visible and unobstructed. Move the cursor to a primary-monitor corner for an emergency stop.",
            "La aplicación se minimiza al activar el bot. Mantén visible y sin cubrir el cliente de League. Mueve el cursor a una esquina del monitor principal para detener el bot.",
        ));
        ui.checkbox(
            &mut self.app.settings.log_visible,
            text.get("Show event log", "Mostrar registro"),
        );
        if self.app.settings.log_visible {
            egui::Frame::new()
                .fill(CARD)
                .corner_radius(8)
                .inner_margin(8)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("event-log")
                        .max_height(120.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for entry in &self.app.log {
                                ui.label(entry);
                            }
                        });
                });
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        ui.heading(text.get("Detection and timing", "Detección y tiempos"));
        ui.add(
            egui::Slider::new(&mut self.app.settings.delay, DELAY_RANGE)
                .step_by(0.01)
                .fixed_decimals(2)
                .suffix(" s")
                .text(text.get("Accept delay", "Retardo de aceptación")),
        );
        ui.add(
            egui::Slider::new(&mut self.app.settings.threshold, THRESHOLD_RANGE)
                .step_by(0.01)
                .fixed_decimals(2)
                .text(text.get("Detection threshold", "Umbral de detección")),
        );
        ui.separator();
        ui.checkbox(
            &mut self.app.settings.auto_deactivate,
            text.get(
                "Stop the bot after sending an accept click",
                "Detener el bot tras enviar el clic de aceptación",
            ),
        );
        ui.checkbox(
            &mut self.app.settings.close_to_tray,
            text.get(
                "Close to the notification area",
                "Minimizar al área de notificación al cerrar",
            ),
        );
        ui.separator();
        ui.heading(text.get("Recognition template", "Plantilla de reconocimiento"));
        ui.label(text.get(
            "The app will minimize. You have three seconds to show the match prompt unobstructed.",
            "La aplicación se minimizará. Tienes tres segundos para mostrar el aviso de partida sin cubrir.",
        ));
        ui.add_enabled_ui(
            self.app.session.is_some() && self.app.state == State::Inactive,
            |ui| {
                if ui
                    .add(Button::new(text.get("Calibrate", "Calibrar")))
                    .clicked()
                {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    self.app.command(Command::Calibrate);
                    self.app.page = Page::Home;
                }
            },
        );
        ui.separator();
        ui.label(text.get("Language", "Idioma"));
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.app.settings.lang, Language::En, "English");
            ui.radio_value(&mut self.app.settings.lang, Language::Es, "Español");
        });
        ui.label(text.get(
            "Use responsibly and follow Riot's terms.",
            "Usa la aplicación de forma responsable y respeta los términos de Riot.",
        ));
        ui.small(concat!("v", env!("LOLAQ_VERSION")));
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.remember_position(ctx, frame);
        self.app.process(ctx);
        if self.app.quit {
            self.app.close = Closed::Quit;
            self.app.command(Command::Deactivate);
            self.app.flush_settings();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|input| input.viewport().close_requested()) {
            self.app.close = if self.app.settings.close_to_tray
                && self.app.tray.as_ref().is_some_and(Tray::is_shown)
            {
                Closed::Hide
            } else {
                self.app.command(Command::Deactivate);
                Closed::Quit
            };
            self.app.flush_settings();
        } else if std::mem::take(&mut self.app.show) {
            self.app.activation.cancel_waiting();
            self.app.update_tray();
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            if self.app.activation.pending() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        } else if self.app.activation.pending() {
            let minimized = frame
                .winit_window()
                .and_then(|window| window.is_minimized())
                == Some(true);
            self.app.complete_activation(minimized);
            if self.app.activation.pending() {
                if self.app.activation.waiting() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let previous = self.app.settings;
        egui::Frame::new().fill(BG).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.header(ui);
            let text = self.app.text();
            egui::Frame::new().inner_margin(12).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.app.page, Page::Home, text.home());
                    ui.selectable_value(&mut self.app.page, Page::Settings, text.settings());
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(if self.app.page == Page::Home {
                        "home"
                    } else {
                        "settings"
                    })
                    .show(ui, |ui| match self.app.page {
                        Page::Home => self.home(ui),
                        Page::Settings => self.settings(ui),
                    });
            });
        });
        fastframe_titlebar::resize(ui);
        fastframe_titlebar::window_menu(frame, ui.ctx());
        self.app.settings_changed(previous, ui.ctx());
    }
}
