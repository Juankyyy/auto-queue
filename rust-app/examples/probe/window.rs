use std::sync::Arc;

use fastframe_graphics::{Graphics, Renderer};
use fastframe_shell::{Closed, Headless, Held, Resident, Shell, Waker};
use fastframe_tray::{Config, Event, MenuItem, Tray};

use crate::instance::Instance;

const TITLE: &str = "LoL Auto Queue — FastFrame probe";

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let software_only = std::env::args_os().any(|arg| arg == "--software-only");
    let waker = Waker::default();
    let Some(instance) = Instance::start(
        windows::core::w!(r"Local\LoLAutoQueue.FastFrameProbe.Show"),
        waker.clone(),
    )?
    else {
        return Ok(());
    };
    let tray_waker = waker.clone();
    let tray = Tray::spawn(
        Config {
            id: "lol-auto-queue-fastframe-probe",
            title: TITLE.into(),
            icon,
            template_icon: None,
            themed_icon: false,
            menu: vec![
                MenuItem::action("show", "Show probe"),
                MenuItem::action("quit", "Exit probe"),
            ],
        },
        move || tray_waker.wake(),
    );
    let graphics = Graphics::new(TITLE);
    let mut dx12 = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    dx12.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
    if software_only {
        dx12.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            adapters
                .iter()
                .find(|adapter| {
                    adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu
                        && surface.is_none_or(|surface| adapter.is_surface_supported(surface))
                })
                .cloned()
                .ok_or_else(|| "No compatible DX12 software adapter".into())
        }));
    }
    let probe = Probe {
        tray,
        quit: false,
        hide: false,
        windows: 0,
        instance,
        show: false,
    };

    Shell::new(probe, &waker).run(|lease| {
        graphics.run_native(
            || {
                let mut options = eframe::NativeOptions {
                    viewport: egui::ViewportBuilder::default()
                        .with_inner_size([380.0, 170.0])
                        .with_title(TITLE),
                    wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
                        wgpu_setup: dx12.clone().into(),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                if software_only {
                    options.glow_options.hardware_acceleration =
                        eframe::egui_glow::HardwareAcceleration::Off;
                }
                options
            },
            || {
                let lease = lease.clone();
                Box::new(move |creation| {
                    let mut probe = lease.take(&creation.egui_ctx);
                    probe.windows += 1;
                    let renderer = fastframe_graphics::renderer().unwrap_or(Renderer::Glow);
                    let adapter = creation
                        .wgpu_render_state
                        .as_ref()
                        .map(|state| state.adapter.get_info());
                    println!(
                        "window={} renderer={renderer:?} adapter={adapter:?} scale={}",
                        probe.windows,
                        creation.egui_ctx.pixels_per_point(),
                    );
                    Ok(Box::new(Window { probe, renderer }))
                })
            },
        )
    })?;
    Ok(())
}

struct Probe {
    tray: Option<Tray>,
    quit: bool,
    hide: bool,
    windows: u32,
    instance: Instance,
    show: bool,
}

impl Probe {
    fn take_actions(&mut self) -> bool {
        let mut show = self.instance.take_show_request();
        if let Some(tray) = &self.tray {
            for event in tray.events() {
                match event {
                    Event::Show | Event::Menu("show") => show = true,
                    Event::Menu("quit") => self.quit = true,
                    _ => {}
                }
            }
        }
        show
    }
}

impl Resident for Probe {
    fn closed(&self) -> Closed {
        if self.hide && !self.quit {
            Closed::Hide
        } else {
            Closed::Quit
        }
    }

    fn window_gone(&mut self) {
        self.hide = false;
        println!("hidden");
    }

    fn headless_frame(&mut self, _ctx: &egui::Context) -> Headless {
        let pending = std::mem::take(&mut self.show);
        let show = self.take_actions() || pending;
        if self.quit {
            Headless::Quit
        } else if show {
            Headless::Show
        } else {
            Headless::Wait
        }
    }

    fn shutdown(&mut self) {
        self.tray = None;
        println!("shutdown");
    }
}

struct Window {
    probe: Held<Probe>,
    renderer: Renderer,
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let show = self.probe.take_actions();
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.probe.quit = true;
        }
        if self.probe.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|input| input.viewport().close_requested()) {
            self.probe.hide = self.probe.tray.as_ref().is_some_and(Tray::is_shown);
            self.probe.show |= show;
        } else if show {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            println!("show requested");
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.heading(TITLE);
        ui.label(format!(
            "Window {} · {:?} · {}%",
            self.probe.windows,
            self.renderer,
            (ui.ctx().pixels_per_point() * 100.0).round()
        ));
        if ui.button("Minimize").clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if ui.button("Exit probe (Esc)").clicked() {
            self.probe.quit = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn icon(size: usize) -> Vec<u8> {
    let original = image::load_from_memory(include_bytes!("../../../assets/icons/app_icon.png"))
        .expect("the embedded app icon is a PNG");
    original
        .resize_exact(
            size as u32,
            size as u32,
            image::imageops::FilterType::Triangle,
        )
        .into_rgba8()
        .into_raw()
}
