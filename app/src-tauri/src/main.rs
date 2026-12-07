//! AI Traffic Lights app. Also the hook helper: `aitl hook <state> --aitl-v1`.
//!
//! Threads: sources hub → engine (owns the core) → light thread, tray, popover.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod defaults;
mod engine;
mod hook_mode;
mod light;
mod popover;
#[allow(dead_code)] // wired in Task 2
mod settings;
mod tray;

use aitl_core::{Config, TrayView};
use engine::{run_engine, Input, Sinks};
use light::luxafor::LightStatus;
use popover::PopoverState;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, RunEvent};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Lets the exit handler turn the light off.
struct ShutdownLight(Mutex<Sender<Option<[u8; 3]>>>);

/// The engine's real outputs.
struct AppSinks {
    light: Sender<Option<[u8; 3]>>,
    tray: tray::TraySink,
    app: AppHandle,
}

impl Sinks for AppSinks {
    fn light(&mut self, rgb: Option<[u8; 3]>) {
        let _ = self.light.send(rgb);
    }
    fn tray(&mut self, view: &TrayView) {
        self.tray.show(view);
    }
    fn popover(&mut self, view: &TrayView) {
        popover::show_view(&self.app, view);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = hook_mode::hook_mode(&args) {
        std::process::exit(code);
    }

    let builder = tauri::Builder::default().plugin(tauri_plugin_positioner::init());
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let app = builder
        .invoke_handler(tauri::generate_handler![popover::dismiss_all, popover::current_view, popover::resize, popover::os_style])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory); // no Dock icon

            let handle = app.handle().clone();
            let (tx, rx) = mpsc::channel::<Input>();

            // Light: its own thread owns the USB device.
            let (light_tx, light_rx) = mpsc::channel();
            let light_status = Arc::new(Mutex::new(LightStatus::NotConnected));
            light::device::spawn_light_thread(light_rx, light_status.clone());

            // Popover state first: the tray and the engine both use it.
            app.manage(PopoverState {
                tx: Mutex::new(tx.clone()),
                last: Mutex::new(None),
                light: light_status,
                hidden_at: AtomicU64::new(0),
                tray_rect: Mutex::new(None),
            });
            popover::setup_popover(&handle)?;

            let icon = tray::build_tray(&handle, tx.clone(), popover::toggle, |app| popover::toggle(app, None))?;

            // Sources → engine. Until the wizard (Plan 4b), detected defaults.
            let sources = defaults::detect();
            let config = Config { herdr_enabled: sources.herdr_enabled, herdr_app_enabled: sources.herdr_app_enabled, ..Config::default() };
            let (msg_tx, msg_rx) = mpsc::channel();
            let hub = aitl_sources::hub::start(sources, msg_tx)?;
            app.manage(Mutex::new(Some(hub)));
            let forward = tx.clone();
            std::thread::spawn(move || {
                for m in msg_rx {
                    if forward.send(Input::Core(m)).is_err() {
                        return;
                    }
                }
            });

            app.manage(ShutdownLight(Mutex::new(light_tx.clone())));
            let sinks = AppSinks { light: light_tx, tray: tray::TraySink { icon, state: tray::TrayState::default() }, app: handle };
            std::thread::spawn(move || run_engine(config, rx, sinks, now_ms));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("build AI Traffic Lights");

    app.run(|app, event| match event {
        // A tray app keeps running with its popover hidden; only "Quit" exits.
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        // Quitting: stop the sources (WSL relays included) and turn the light off.
        RunEvent::Exit => {
            if let Some(hub) = app.state::<Mutex<Option<aitl_sources::hub::Hub>>>().lock().ok().and_then(|mut h| h.take()) {
                hub.stop();
            }
            if let Ok(tx) = app.state::<ShutdownLight>().0.lock() {
                let _ = tx.send(None);
            }
            std::thread::sleep(std::time::Duration::from_millis(300)); // let the light thread write "off"
        }
        _ => {}
    });
}
