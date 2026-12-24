#[cfg(test)]
mod activation_tests;
mod i18n;
mod instance;
mod placement;
mod save;
mod startup;
mod window;

use std::{
    collections::VecDeque,
    ffi::OsString,
    io,
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use fastframe_graphics::{Dialog, Graphics};
use fastframe_shell::{Closed, Headless, Resident, Shell, Waker};
use fastframe_tray::{Config, Event as TrayEvent, MenuItem, Tray};
use image::{RgbaImage, imageops::FilterType};
use lol_auto_queue::{
    APP_NAME,
    data::{Language, Settings, Store},
    engine::{CalibrationFailure, Command, Event, Session, State},
};

use self::{i18n::Text, instance::Instance, save::Writer};

const SAVE_DELAY: Duration = Duration::from_millis(300);
const LOG_LIMIT: usize = 100;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let waker = Waker::default();
    let Some(instance) =
        Instance::start(windows::core::w!(r"Local\LoLAutoQueue.Show"), waker.clone())?
    else {
        return Ok(());
    };
    let options = Options::parse(std::env::args_os().skip(1))?;
    let startup_profile = options.profile_dir.clone();
    let store = match options.profile_dir {
        Some(path) => Store::new(path, Vec::new())?,
        None => Store::discover()?,
    };
    let migration_error = store.migrate_legacy().err();
    let loaded = store.load_settings()?;
    let settings = loaded.settings;
    let engine_waker = waker.clone();
    let session = Session::start(store.clone(), settings, move || engine_waker.wake())?;
    let writer = Writer::start(store, waker.clone())?;
    let tray_waker = waker.clone();
    let tray = Tray::spawn(
        Config {
            id: "lol-auto-queue",
            title: APP_NAME.into(),
            icon: idle_icon,
            template_icon: None,
            themed_icon: false,
            menu: vec![
                MenuItem::action("show", ""),
                MenuItem::action("enable", ""),
                MenuItem::action("disable", "").visible(false),
                MenuItem::action("settings", ""),
                MenuItem::Separator,
                MenuItem::action("quit", ""),
            ],
        },
        move || tray_waker.wake(),
    );
    let mut app = App {
        session: Some(session),
        writer,
        tray,
        instance,
        settings,
        startup_profile,
        state: State::Inactive,
        client: ClientStatus::Unknown,
        calibration_result: None,
        log: VecDeque::new(),
        save_due: None,
        page: Page::Home,
        close: Closed::Quit,
        quit: false,
        show: false,
        activation: Activation::default(),
    };
    let text = Text(settings.lang);
    app.log(text.get(
        "Ready. Start the bot when you enter the queue.",
        "Listo. Activa el bot al entrar en cola.",
    ));
    if let Some(error) = migration_error {
        app.log(format!(
            "{}: {error}",
            text.get("Profile migration", "Migración del perfil")
        ));
    }
    if let Some(error) = loaded.diagnostic {
        app.log(format!(
            "{}: {error}",
            text.get(
                "Unable to load settings",
                "No se pudieron cargar los ajustes"
            )
        ));
    }
    if app.tray.is_none() {
        app.log(text.get(
            "The notification area is unavailable.",
            "El área de notificación no está disponible.",
        ));
    }
    app.update_tray();
    fastframe_titlebar::init();
    fastframe_titlebar::set_enabled(true);

    let mut dx12 = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    dx12.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
    let icon = Arc::new(egui::IconData {
        rgba: app_icon().as_raw().clone(),
        width: app_icon().width(),
        height: app_icon().height(),
    });
    let result = Shell::new(app, &waker).start_hidden(options.start_hidden).run(|lease| {
        let language = lease.peek(|app| app.settings.lang);
        let graphics = Graphics::new(APP_NAME).dialog(move |trouble| {
            if language == Language::En {
                Dialog::english(trouble)
            } else {
                Dialog {
                    title: format!("{APP_NAME} no puede abrir su ventana"),
                    body: format!(
                        "No se pudo iniciar OpenGL ni Direct3D. Comprueba el controlador gráfico de Windows.\n\nDetalles: {}",
                        trouble.details
                    ),
                    link: None,
                    open_label: String::new(),
                    close_label: "Cerrar".into(),
                }
            }
        });
        graphics.run_native(
            || eframe::NativeOptions {
                viewport: window::viewport(Arc::clone(&icon)),
                wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
                    wgpu_setup: dx12.clone().into(),
                    ..Default::default()
                },
                ..Default::default()
            },
            || {
                let lease = lease.clone();
                Box::new(move |creation| {
                    let app = lease.take(&creation.egui_ctx);
                    Ok(Box::new(window::Window::new(app, creation)))
                })
            },
        )
    });
    waker.detach();
    result?;
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    profile_dir: Option<PathBuf>,
    start_hidden: bool,
}

impl Options {
    fn parse(args: impl IntoIterator<Item = OsString>) -> io::Result<Self> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--start-hidden" && !options.start_hidden {
                options.start_hidden = true;
            } else if arg == "--profile-dir" && options.profile_dir.is_none() {
                let path = args.next().ok_or_else(invalid_options)?;
                if path.is_empty() || path == "--start-hidden" || path == "--profile-dir" {
                    return Err(invalid_options());
                }
                options.profile_dir = Some(path.into());
            } else {
                return Err(invalid_options());
            }
        }
        Ok(options)
    }
}

fn invalid_options() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "usage: LoLAutoQueue [--start-hidden] [--profile-dir <absolute path>]",
    )
}

#[cfg(test)]
mod options_tests {
    use super::*;

    fn parse(args: &[&str]) -> io::Result<Options> {
        Options::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn supports_default_profile_and_hidden_start_in_either_order() {
        assert_eq!(parse(&[]).unwrap(), Options::default());
        assert!(parse(&["--start-hidden"]).unwrap().start_hidden);
        let expected = Options {
            profile_dir: Some(PathBuf::from(r"C:\profile")),
            start_hidden: true,
        };
        assert_eq!(
            parse(&["--profile-dir", r"C:\profile", "--start-hidden"]).unwrap(),
            expected
        );
        assert_eq!(
            parse(&["--start-hidden", "--profile-dir", r"C:\profile"]).unwrap(),
            expected
        );
        assert!(
            !parse(&["--profile-dir", r"C:\profile"])
                .unwrap()
                .start_hidden
        );
    }

    #[test]
    fn rejects_missing_duplicate_and_unknown_options() {
        for args in [
            &["--profile-dir"][..],
            &["--profile-dir", "--start-hidden"],
            &["--start-hidden", "--start-hidden"],
            &["--profile-dir", "one", "--profile-dir", "two"],
            &["--unknown"],
        ] {
            assert_eq!(parse(args).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Detection,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ClientStatus {
    #[default]
    Unknown,
    Available,
    Unavailable,
    Closed,
}

impl ClientStatus {
    fn after(self, event: &Event) -> Self {
        match event {
            Event::StateChanged(State::Inactive) | Event::WorkerStopped => Self::Unknown,
            Event::StateChanged(State::WaitingToClick)
            | Event::ClientAvailable
            | Event::WaitingForPrompt => Self::Available,
            Event::ClientUnavailable => Self::Unavailable,
            Event::ClientClosed => Self::Closed,
            _ => self,
        }
    }
}

struct App {
    session: Option<Session>,
    writer: Writer,
    tray: Option<Tray>,
    instance: Instance,
    settings: Settings,
    startup_profile: Option<PathBuf>,
    state: State,
    client: ClientStatus,
    calibration_result: Option<Result<(), CalibrationFailure>>,
    log: VecDeque<String>,
    save_due: Option<Instant>,
    page: Page,
    close: Closed,
    quit: bool,
    show: bool,
    activation: Activation,
}

#[derive(Default)]
enum Activation {
    #[default]
    Idle,
    Waiting,
    Starting(Instant),
}

#[derive(Debug, PartialEq, Eq)]
enum ActivationDecision {
    Wait,
    Start,
    StartFailed,
}

impl Activation {
    fn request(&mut self) {
        if matches!(self, Self::Idle) {
            *self = Self::Waiting;
        }
    }

    fn cancel(&mut self) {
        *self = Self::Idle;
    }

    fn pending(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    fn confirm(&mut self, state: State) {
        if matches!(self, Self::Starting(_)) && state != State::Inactive {
            self.cancel();
        }
    }

    fn decide(&mut self, now: Instant) -> ActivationDecision {
        match *self {
            Self::Waiting => {
                *self = Self::Starting(now);
                ActivationDecision::Start
            }
            Self::Starting(since)
                if now.saturating_duration_since(since) >= Duration::from_secs(3) =>
            {
                self.cancel();
                ActivationDecision::StartFailed
            }
            _ => ActivationDecision::Wait,
        }
    }
}

impl App {
    fn log(&mut self, line: impl Into<String>) {
        if !self.settings.log_visible {
            return;
        }
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back(line.into());
    }

    fn text(&self) -> Text {
        Text(self.settings.lang)
    }

    fn state_label(&self) -> &'static str {
        if self.activation.pending() && self.state == State::Inactive {
            self.text().get("Starting", "Activando")
        } else if self.state == State::Inactive && self.client == ClientStatus::Closed {
            self.text().get("Bot stopped", "Bot detenido")
        } else if self.state == State::Searching && self.client != ClientStatus::Unknown {
            self.text()
                .get("Waiting for match prompt", "Esperando el aviso de partida")
        } else {
            self.text().state(self.state)
        }
    }

    fn command(&mut self, command: Command) {
        if matches!(command, Command::Deactivate | Command::Calibrate) {
            self.activation.cancel();
            self.update_tray();
        }
        if let Some(session) = &self.session
            && !session.send(command)
        {
            self.worker_stopped();
        }
    }

    fn request_activation(&mut self) {
        if self.session.is_some() && self.state == State::Inactive && !self.activation.pending() {
            self.client = ClientStatus::Unknown;
            self.activation.request();
            self.update_tray();
        }
    }

    fn complete_activation(&mut self) {
        let was_pending = self.activation.pending();
        match self.activation.decide(Instant::now()) {
            ActivationDecision::Wait => {}
            ActivationDecision::Start => self.command(Command::Activate),
            ActivationDecision::StartFailed => {
                self.command(Command::Deactivate);
                let text = self.text();
                self.log(text.get(
                    "The bot did not confirm startup and was stopped.",
                    "El bot no confirmó el inicio y se detuvo.",
                ));
            }
        }
        if was_pending && !self.activation.pending() {
            self.update_tray();
        }
    }

    fn worker_stopped(&mut self) {
        self.activation.cancel();
        self.session = None;
        self.state = State::Inactive;
        self.client = ClientStatus::Unknown;
        self.update_tray();
        let text = self.text();
        self.log(text.get("The queue worker stopped.", "El motor de cola se detuvo."));
    }

    fn settings_changed(&mut self, previous: Settings, ctx: &egui::Context) {
        if self.settings == previous {
            return;
        }
        if (
            self.settings.delay,
            self.settings.threshold,
            self.settings.auto_deactivate,
        ) != (previous.delay, previous.threshold, previous.auto_deactivate)
        {
            self.command(Command::SetSettings(self.settings));
        }
        if self.settings.lang != previous.lang {
            self.update_tray();
        }
        self.schedule_save(ctx);
    }

    fn schedule_save(&mut self, ctx: &egui::Context) {
        self.save_due = Some(Instant::now() + SAVE_DELAY);
        ctx.request_repaint_after(SAVE_DELAY);
    }

    fn flush_settings(&mut self) {
        if self.save_due.take().is_some() && !self.writer.save(self.settings) {
            let text = self.text();
            self.log(text.get(
                "Settings could not be saved.",
                "No se pudieron guardar los ajustes.",
            ));
        }
    }

    fn update_tray(&mut self) {
        let text = self.text();
        let label = self.state_label();
        if let Some(tray) = &mut self.tray {
            let active = self.state != State::Inactive || self.activation.pending();
            tray.set_label("show", text.get("Show window", "Mostrar ventana"));
            tray.set_label("enable", text.get("Enable bot", "Activar bot"));
            tray.set_label("disable", text.get("Stop bot", "Detener bot"));
            tray.set_label("settings", text.get("Open settings", "Abrir ajustes"));
            tray.set_label("quit", text.get("Exit", "Salir"));
            tray.set_enabled("enable", self.session.is_some());
            tray.set_visible("enable", !active);
            tray.set_visible("disable", active);
            tray.set_tooltip(format!("{APP_NAME} — {label}"));
            tray.set_icon(if active { active_icon } else { idle_icon }, None);
        }
    }

    fn handle_engine(&mut self) {
        let events: Vec<_> = self.session.iter().flat_map(Session::events).collect();
        let text = self.text();
        for event in events {
            let client = self.client.after(&event);
            if client != self.client {
                self.client = client;
                self.update_tray();
            }
            let message = match event {
                Event::StateChanged(state) => {
                    self.state = state;
                    self.activation.confirm(state);
                    self.update_tray();
                    self.text().state(state)
                }
                Event::ClickSent => text.get("Accept click sent.", "Clic de aceptación enviado."),
                Event::ClickSkipped => {
                    text.get("Accept click skipped.", "Se omitió el clic de aceptación.")
                }
                Event::EmergencyStop => text.get(
                    "Corner safety stop.",
                    "Parada de emergencia por cursor en la esquina.",
                ),
                Event::ClientUnavailable => {
                    text.get(
                        "The client cannot be captured right now; a covered match prompt cannot be detected.",
                        "No se puede capturar el cliente ahora; un aviso de partida cubierto no se puede detectar.",
                    )
                }
                Event::ClientAvailable => text.get(
                    "The League client can be captured again.",
                    "Se puede volver a capturar el cliente de League.",
                ),
                Event::ClientClosed => text.get(
                    "League client not found. The bot was stopped.",
                    "No se encontró el cliente de League. El bot se detuvo.",
                ),
                Event::WaitingForPrompt => text.get(
                    "Waiting for a match prompt.",
                    "Esperando el aviso de partida.",
                ),
                Event::CalibrationSaved => {
                    self.calibration_result = Some(Ok(()));
                    text.get("Template saved.", "Plantilla guardada.")
                }
                Event::CalibrationFailed(reason) => {
                    let message = match &reason {
                        CalibrationFailure::ClientUnavailable => text.get(
                            "Calibration failed: the League client could not be captured. Keep it visible and unobstructed on one monitor.",
                            "Falló la calibración: no se pudo capturar el cliente de League. Mantenlo visible, sin cubrir y en un solo monitor.",
                        ).to_owned(),
                        CalibrationFailure::ButtonNotFound => text.get(
                            "Calibration failed: the accept button was not detected in the client.",
                            "Falló la calibración: no se detectó el botón de aceptar en el cliente.",
                        ).to_owned(),
                        CalibrationFailure::Capture(error) => format!(
                            "{}: {error}",
                            text.get("Calibration capture failed", "Falló la captura para calibrar")
                        ),
                        CalibrationFailure::Template(error) => format!(
                            "{}: {error}",
                            text.get("The calibration template could not be saved", "No se pudo guardar la plantilla de calibración")
                        ),
                        CalibrationFailure::Safety(error) => format!(
                            "{}: {error}",
                            text.get("Calibration safety check failed", "Falló la comprobación de seguridad de la calibración")
                        ),
                    };
                    self.calibration_result = Some(Err(reason));
                    self.log(message);
                    continue;
                }
                Event::Diagnostic(error) => {
                    self.log(format!(
                        "{}: {error}",
                        text.get("Queue worker", "Motor de cola")
                    ));
                    continue;
                }
                Event::WorkerStopped => {
                    self.worker_stopped();
                    continue;
                }
            };
            self.log(message);
        }
    }

    fn process(&mut self, ctx: &egui::Context) {
        self.handle_engine();
        self.show |= self.instance.take_show_request();
        let actions = self.tray.as_ref().map_or_else(Vec::new, Tray::events);
        self.quit |= actions.contains(&TrayEvent::Menu("quit"));
        if !self.quit {
            for action in actions {
                match action {
                    TrayEvent::Show | TrayEvent::Menu("show") => self.show = true,
                    TrayEvent::Menu("settings") => {
                        self.page = Page::Settings;
                        self.show = true;
                    }
                    TrayEvent::Menu("enable") => {
                        self.request_activation();
                    }
                    TrayEvent::Menu("disable") => self.command(Command::Deactivate),
                    _ => {}
                }
            }
        }
        let errors: Vec<_> = self.writer.errors().collect();
        for error in errors {
            let text = self.text();
            self.log(format!(
                "{}: {error}",
                text.get(
                    "Unable to save settings",
                    "No se pudieron guardar los ajustes"
                )
            ));
        }
        if let Some(due) = self.save_due {
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.flush_settings();
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }
}

impl Resident for App {
    fn start_hidden(&mut self) -> bool {
        self.tray.as_ref().is_some_and(Tray::is_shown)
    }

    fn closed(&self) -> Closed {
        self.close
    }

    fn window_gone(&mut self) {
        self.close = Closed::Quit;
    }

    fn headless_frame(&mut self, ctx: &egui::Context) -> Headless {
        self.process(ctx);
        if self.quit {
            Headless::Quit
        } else if std::mem::take(&mut self.show) {
            Headless::Show
        } else {
            self.complete_activation();
            Headless::WaitFor(if self.activation.pending() {
                Duration::from_millis(100)
            } else {
                Duration::MAX
            })
        }
    }

    fn shutdown(&mut self) {
        if let Some(session) = self.session.take()
            && session.shutdown().is_err()
        {
            eprintln!("Queue worker stopped unexpectedly.");
        }
        self.flush_settings();
        self.tray = None;
    }
}

fn app_icon() -> &'static RgbaImage {
    static ICON: OnceLock<RgbaImage> = OnceLock::new();
    ICON.get_or_init(|| {
        image::load_from_memory(include_bytes!("../../assets/icons/app_icon.png"))
            .expect("the embedded app icon is a PNG")
            .into_rgba8()
    })
}

fn idle_icon(size: usize) -> Vec<u8> {
    image::imageops::resize(app_icon(), size as u32, size as u32, FilterType::Triangle).into_raw()
}

fn active_icon(size: usize) -> Vec<u8> {
    let mut icon = idle_icon(size);
    let radius = (size / 5).max(1);
    let center = size.saturating_sub(radius);
    for y in center.saturating_sub(radius)..size {
        for x in center.saturating_sub(radius)..size {
            if x.abs_diff(center).pow(2) + y.abs_diff(center).pow(2) < radius.pow(2) {
                let start = (y * size + x) * 4;
                icon[start..start + 4].copy_from_slice(&[0, 230, 118, 255]);
            }
        }
    }
    icon
}
