use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use fastframe_shell::{Closed, Held};
use fastframe_tray::Tray;
use fastframe_ui::{
    Alert, Button, ButtonGroup, Disclosure, GroupBox, Look, Slider, TabBar, Theme, Toggle,
};
use lol_auto_queue::{
    APP_NAME,
    data::{DELAY_RANGE, Language, THRESHOLD_RANGE},
    engine::{Command, State},
};

use super::{App, ClientStatus, Page, placement, startup};

const BG: egui::Color32 = egui::Color32::from_rgb(12, 19, 30);
const CARD: egui::Color32 = egui::Color32::from_rgb(26, 38, 54);
const GOLD: egui::Color32 = egui::Color32::from_rgb(237, 199, 128);
const CYAN: egui::Color32 = egui::Color32::from_rgb(144, 239, 225);
const MUTED: egui::Color32 = egui::Color32::from_rgb(190, 202, 218);

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let regular = egui::FontData::from_static(include_bytes!(
        "../../assets/fonts/SpaceGrotesk-Regular.ttf"
    ))
    .tweak(egui::FontTweak {
        hinting: Some(false),
        ..Default::default()
    });
    let bold =
        egui::FontData::from_static(include_bytes!("../../assets/fonts/SpaceGrotesk-Bold.ttf"))
            .tweak(egui::FontTweak {
                hinting: Some(false),
                ..Default::default()
            });
    fonts
        .font_data
        .insert("space-grotesk".into(), Arc::new(regular));
    fonts
        .font_data
        .insert("space-grotesk-bold".into(), Arc::new(bold));
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "space-grotesk".into());
    fonts.families.insert(
        egui::FontFamily::Name("space-bold".into()),
        vec!["space-grotesk-bold".into(), "space-grotesk".into()],
    );
    fonts
}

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
    startup: Result<startup::State, String>,
}

impl Window {
    pub fn new(app: Held<App>, creation: &eframe::CreationContext<'_>) -> Self {
        let ctx = &creation.egui_ctx;
        ctx.set_theme(egui::Theme::Dark);
        fastframe_ui::set_look(
            ctx,
            Look::studio().with_theme(Theme::cyan()).egui_visuals(true),
        );
        ctx.set_fonts(font_definitions());
        egui_extras::install_image_loaders(ctx);
        fastframe_titlebar::install(ctx);
        if let Some(position) = app.settings.pos
            && let Some(window) = creation.winit_window()
        {
            placement::restore(window, position);
        }
        let startup =
            startup::state(app.startup_profile.as_deref()).map_err(|error| error.to_string());
        Self { app, startup }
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
                ui.label(
                    egui::RichText::new(APP_NAME)
                        .color(GOLD)
                        .size(14.0)
                        .family(egui::FontFamily::Name("space-bold".into())),
                );
                ui.label(
                    egui::RichText::new(concat!("v", env!("LOLAQ_VERSION")))
                        .size(12.0)
                        .color(MUTED),
                );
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
        let height_id = ui.scope_id().with("home-card-height");
        let previous_height = ui.ctx().data(|data| data.get_temp::<f32>(height_id));
        if let Some(height) = previous_height {
            ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
        }
        let card = egui::Frame::new()
            .fill(CARD)
            .corner_radius(10)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new(text.get("Bot status", "Estado del bot")).size(12.0).color(MUTED));
                ui.vertical(|ui| {
                    let color = if !active { GOLD } else { CYAN };
                    let state_size = if state == State::Inactive && !active { 32.0 } else { 18.0 };
                    ui.heading(egui::RichText::new(self.app.state_label()).size(state_size).color(color).family(egui::FontFamily::Name("space-bold".into())));
                    let description = if self.app.session.is_none() {
                        text.get("The queue worker stopped. Restart the application.", "El motor de cola se detuvo. Reinicia la aplicación.")
                    } else if self.app.activation.pending() {
                        text.get("Starting the bot.", "Activando el bot.")
                    } else {
                        match state {
                            State::Inactive if self.app.client == ClientStatus::Closed => text.get("The League client was not found. Open it before starting the bot.", "No se encontró el cliente de League. Ábrelo antes de activar el bot."),
                            State::Inactive => "",
                            State::Searching if self.app.client != ClientStatus::Unknown => text.get("The bot is active. The match prompt must be visible to accept it.", "El bot está activo. El aviso de partida debe estar visible para aceptarlo."),
                            State::Searching => text.get("Checking the League client.", "Comprobando el cliente de League."),
                            State::WaitingToClick => text.get("Checking the prompt before sending the click.", "Se comprobará el aviso antes de enviar el clic."),
                            State::Cooldown => text.get("Waiting for the current prompt to disappear.", "Esperando a que desaparezca el aviso actual."),
                            State::Calibrating { .. } => text.get("Keep the match prompt visible and unobstructed.", "Mantén el aviso de partida visible y sin cubrir."),
                        }
                    };
                    if !description.is_empty() {
                        ui.label(egui::RichText::new(description).color(MUTED));
                    }
                    if let State::Calibrating { ends_at } = state {
                        let left = ends_at.saturating_duration_since(Instant::now());
                        ui.label(format!("{} s", left.as_secs_f32().ceil()));
                        if !left.is_zero() {
                            let next = left.as_secs_f64() - (left.as_secs_f64().ceil() - 1.0);
                            ui.ctx().request_repaint_after(Duration::from_secs_f64(next.max(0.01)));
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
                        let label = egui::RichText::new(label)
                            .size(20.0)
                            .family(egui::FontFamily::Name("space-bold".into()));
                        if ui.add(Button::primary(label).min_width(ui.available_width()).height(46.0)).clicked() {
                            if !active {
                                self.app.request_activation();
                                ui.ctx().request_repaint();
                            } else {
                                self.app.command(Command::Deactivate);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(if active {
                            text.get(
                                "Emergency stop: move the cursor to a primary-monitor corner.",
                                "Parada de emergencia: lleva el cursor a una esquina del monitor principal.",
                            )
                        } else {
                            text.get(
                                "The match prompt must be visible and unobstructed to accept it.",
                                "El aviso de partida debe estar visible y sin cubrir para aceptarlo.",
                            )
                        })
                        .color(MUTED)
                        .size(12.0),
                    );
                });
                });
            });
        let height = card.response.rect.height();
        if previous_height != Some(height) {
            ui.ctx()
                .data_mut(|data| data.insert_temp(height_id, height));
            ui.ctx().request_repaint();
        }
    }

    fn queue_mode(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        GroupBox::new()
            .title(text.get("Queue mode", "Modo de cola"))
            .fill()
            .show(ui, |ui| {
                let mut selection = vec![usize::from(!self.app.settings.auto_deactivate)];
                ButtonGroup::new()
                    .button(Button::new(text.get("One match", "Una partida")))
                    .button(Button::new(text.get("Continuous", "Continuo")))
                    .selection(&mut selection)
                    .show(ui);
                if let Some(&selected) = selection.first() {
                    self.app.settings.auto_deactivate = selected == 0;
                }
                ui.label(
                    egui::RichText::new(if self.app.settings.auto_deactivate {
                        text.get(
                            "Stops after sending an accept click.",
                            "Se detiene tras enviar un clic de aceptación.",
                        )
                    } else {
                        text.get(
                            "Keeps searching until you stop the bot.",
                            "Sigue buscando hasta que detengas el bot.",
                        )
                    })
                    .size(12.0)
                    .color(MUTED),
                );
            });
    }

    fn detection(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        GroupBox::new()
            .title(text.get("Accept delay", "Retardo de aceptación"))
            .fill()
            .show(ui, |ui| {
                ui.label(format!("{:.2} s", self.app.settings.delay));
                let mut delay = self.app.settings.delay as f32;
                if ui
                    .add(
                        Slider::new(
                            &mut delay,
                            *DELAY_RANGE.start() as f32..=*DELAY_RANGE.end() as f32,
                        )
                        .step(0.01)
                        .label(text.get("Accept delay", "Retardo de aceptación")),
                    )
                    .changed()
                {
                    self.app.settings.delay = (f64::from(delay) * 100.0).round() / 100.0;
                }
            });
        ui.add_space(10.0);
        GroupBox::new().title(text.get("Calibration", "Calibración")).fill().show(ui, |ui| {
        ui.label(text.get(
            "The app will minimize. You have three seconds to show the match prompt unobstructed.",
            "La aplicación se minimizará. Tienes tres segundos para mostrar el aviso de partida sin cubrir.",
        ));
        if let State::Calibrating { ends_at } = self.app.state {
            let left = ends_at.saturating_duration_since(Instant::now());
            ui.label(format!("{} s", left.as_secs_f32().ceil()));
            if !left.is_zero() {
                let next = left.as_secs_f64() - (left.as_secs_f64().ceil() - 1.0);
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(next.max(0.01)));
            }
        }
        if let Some(result) = &self.app.calibration_result {
            use lol_auto_queue::engine::CalibrationFailure;
            let message = match result {
                Ok(()) => text.get("Template saved.", "Plantilla guardada.").to_owned(),
                Err(reason) => match reason {
                    CalibrationFailure::ClientUnavailable => text.get("Could not capture the client. Keep it visible and unobstructed on one monitor.", "No se pudo capturar el cliente. Mantenlo visible, sin cubrir y en un solo monitor.").to_owned(),
                    CalibrationFailure::ButtonNotFound => text.get("Accept button not detected. Show the match prompt and try again.", "No se detectó el botón de aceptar. Muestra el aviso de partida y vuelve a intentarlo.").to_owned(),
                    CalibrationFailure::Capture(error) => format!("{}: {error}", text.get("Capture failed", "Falló la captura")),
                    CalibrationFailure::Template(error) => format!("{}: {error}", text.get("Could not save the template", "No se pudo guardar la plantilla")),
                    CalibrationFailure::Safety(error) => format!("{}: {error}", text.get("Safety check failed", "Falló la comprobación de seguridad")),
                },
            };
            if result.is_ok() {
                Alert::success(message).show(ui);
            } else {
                Alert::warning(message).show(ui);
            }
        }
        let calibrating = matches!(self.app.state, State::Calibrating { .. });
        ui.add_enabled_ui(
            self.app.session.is_some()
                && (calibrating
                    || (self.app.state == State::Inactive && !self.app.activation.pending())),
            |ui| {
                if ui
                    .add(Button::new(if calibrating {
                        text.get("Cancel calibration", "Cancelar calibración")
                    } else if matches!(self.app.calibration_result, Some(Err(_))) {
                        text.get("Retry calibration", "Reintentar calibración")
                    } else {
                        text.get("Calibrate", "Calibrar")
                    }))
                    .clicked()
                {
                    if calibrating {
                        self.app.command(Command::Deactivate);
                    } else {
                        self.app.calibration_result = None;
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        self.app.command(Command::Calibrate);
                    }
                }
            },
        );
        });
        ui.add_space(10.0);
        Disclosure::new(text.get("Advanced", "Avanzado"))
            .id_salt("detection-advanced")
            .show(ui, |ui| {
                ui.label(format!(
                    "{}: {:.0} %",
                    text.get("Detection threshold", "Umbral de detección"),
                    self.app.settings.threshold * 100.0
                ));
                let mut percent = (self.app.settings.threshold * 100.0) as f32;
                if ui
                    .add(
                        Slider::new(
                            &mut percent,
                            (*THRESHOLD_RANGE.start() * 100.0) as f32
                                ..=(*THRESHOLD_RANGE.end() * 100.0) as f32,
                        )
                        .step(1.0)
                        .label(text.get("Detection threshold", "Umbral de detección")),
                    )
                    .changed()
                {
                    self.app.settings.threshold = f64::from(percent.round()) / 100.0;
                }
            });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let text = self.app.text();
        self.queue_mode(ui);
        ui.add_space(10.0);
        GroupBox::new()
            .title(text.get("Application", "Aplicación"))
            .fill()
            .show(ui, |ui| {
                match &self.startup {
                    Ok(state) => {
                        let mut requested = *state == startup::State::On;
                        let previous = *state;
                        if ui
                            .add(Toggle::new(
                                &mut requested,
                                text.get("Start with Windows", "Iniciar con Windows"),
                            ))
                            .changed()
                        {
                            match startup::set_enabled(
                                requested,
                                self.app.startup_profile.as_deref(),
                            ) {
                                Ok(()) => self.startup = Ok(if requested {
                                    startup::State::On
                                } else {
                                    startup::State::Off
                                }),
                                Err(error) => {
                                    self.startup = Err(error.to_string());
                                }
                            }
                        }
                        if previous == startup::State::Blocked || previous == startup::State::Outdated {
                            ui.label(if previous == startup::State::Blocked {
                                text.get(
                                    "Windows has disabled this startup entry. Turn it on here to re-enable it.",
                                    "Windows ha desactivado esta entrada de inicio. Actívala aquí para volver a habilitarla.",
                                )
                            } else {
                                text.get(
                                    "The startup entry points to a different executable or profile. Turn it on to update it.",
                                    "La entrada de inicio apunta a otro ejecutable o perfil. Actívala para actualizarla.",
                                )
                            });
                            if ui.add(Button::new(text.get("Remove startup entry", "Eliminar entrada de inicio"))).clicked() {
                                self.startup = startup::set_enabled(false, self.app.startup_profile.as_deref())
                                    .map(|()| startup::State::Off)
                                    .map_err(|error| error.to_string());
                            }
                        }
                    }
                    Err(error) => {
                        Alert::warning(format!(
                            "{}: {error}",
                            text.get(
                                "Unable to manage Windows startup",
                                "No se pudo gestionar el inicio con Windows"
                            )
                        ))
                        .show(ui);
                        if ui
                            .add(Button::new(text.get("Retry", "Reintentar")))
                            .clicked()
                        {
                            self.startup = startup::state(self.app.startup_profile.as_deref())
                                .map_err(|error| error.to_string());
                        }
                    }
                }
                ui.add(Toggle::new(
                    &mut self.app.settings.close_to_tray,
                    text.get(
                        "Close to the notification area",
                        "Minimizar al área de notificación al cerrar",
                    ),
                ));
                ui.label(text.get("Language", "Idioma"));
                let mut language = Some(self.app.settings.lang);
                ui.add(
                    fastframe_ui::Combobox::new("language", &mut language)
                        .label(text.get("Language", "Idioma"))
                        .item(Language::En, "English")
                        .item(Language::Es, "Español"),
                );
                if let Some(language) = language {
                    self.app.settings.lang = language;
                }
                ui.label(text.get(
                    "Use responsibly and follow Riot's terms.",
                    "Usa la aplicación de forma responsable y respeta los términos de Riot.",
                ));
            });
        ui.add_space(10.0);
        GroupBox::new()
            .title(text.get("Event log", "Registro de actividad"))
            .fill()
            .show(ui, |ui| {
                ui.add(Toggle::new(
                    &mut self.app.settings.log_visible,
                    text.get("Record activity", "Registrar actividad"),
                ));
                if self.app.settings.log_visible {
                    egui::ScrollArea::vertical()
                        .id_salt("event-log")
                        .max_height(120.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for entry in &self.app.log {
                                ui.label(entry);
                            }
                        });
                }
            });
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
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            if self.app.activation.pending() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        } else if self.app.activation.pending() {
            self.app.complete_activation();
            if self.app.activation.pending() {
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
                let mut selected = match self.app.page {
                    Page::Home => 0,
                    Page::Detection => 1,
                    Page::Settings => 2,
                };
                TabBar::new("main-tabs", &mut selected)
                    .tabs([text.home(), text.detection(), text.settings()])
                    .fill()
                    .show(ui);
                let previous_page = self.app.page;
                self.app.page = match selected {
                    1 => Page::Detection,
                    2 => Page::Settings,
                    _ => Page::Home,
                };
                if previous_page != Page::Settings && self.app.page == Page::Settings {
                    self.startup = startup::state(self.app.startup_profile.as_deref())
                        .map_err(|error| error.to_string());
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(match self.app.page {
                        Page::Home => "home",
                        Page::Detection => "detection",
                        Page::Settings => "settings",
                    })
                    .show(ui, |ui| match self.app.page {
                        Page::Home => self.home(ui),
                        Page::Detection => self.detection(ui),
                        Page::Settings => self.settings(ui),
                    });
            });
        });
        fastframe_titlebar::resize(ui);
        fastframe_titlebar::window_menu(frame, ui.ctx());
        self.app.settings_changed(previous, ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::font_definitions;

    #[test]
    fn space_grotesk_fonts_use_the_selected_hinting_setting() {
        let fonts = font_definitions();
        let regular = &fonts.font_data["space-grotesk"].tweak;
        let bold = &fonts.font_data["space-grotesk-bold"].tweak;
        assert_eq!(regular.hinting, Some(false));
        assert_eq!(regular.subpixel_binning, None);
        assert_eq!(bold.hinting, Some(false));
        assert_eq!(bold.subpixel_binning, None);
        assert_eq!(
            fonts.families[&egui::FontFamily::Proportional][0],
            "space-grotesk"
        );
    }
}
