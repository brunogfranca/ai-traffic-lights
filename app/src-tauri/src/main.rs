//! Tally Light app. Also the hook helper: `aitl hook <state> --aitl-v1`.
//!
//! Threads: sources hub → engine (owns the core) → light thread, tray, popover.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;
mod defaults;
mod detect;
mod material;
mod wizard_close;
mod engine;
mod hook_mode;
mod hooks;
mod light;
mod popover;
mod settings;
mod settings_fit;
mod sound;
mod tray;
mod tray_art;
mod updates;

use aitl_core::{Config, TrayView};
use engine::{run_engine, Input, Sinks};
use light::device::LightCommand;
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

/// The real targets of a settings change.
struct AppTargets {
    tx: Sender<Input>,
    app: AppHandle,
    left: Arc<Mutex<settings::LeftClick>>,
}

impl AppTargets {
    fn hub(&self, f: impl FnOnce(&aitl_sources::hub::Hub)) {
        if let Ok(h) = self.app.state::<Mutex<Option<aitl_sources::hub::Hub>>>().lock() {
            if let Some(hub) = h.as_ref() {
                f(hub);
            }
        }
    }
}

impl controller::Targets for AppTargets {
    fn core(&mut self, c: Config) {
        let _ = self.tx.send(Input::Core(aitl_core::Message::SetConfig(c)));
    }
    fn herdr(&mut self, on: bool) {
        self.hub(|h| h.set_herdr_enabled(on));
    }
    fn herdr_app(&mut self, on: bool, m: aitl_sources::hub::Machines) {
        self.hub(|h| h.set_herdr_app(on, m));
    }
    fn wsl(&mut self, distros: Vec<String>) {
        self.hub(|h| h.set_wsl_distros(distros));
    }
    fn left_click(&mut self, l: settings::LeftClick) {
        if let Ok(mut left) = self.left.lock() {
            *left = l;
        }
    }
    fn sound(&mut self, s: sound::SoundSettings) {
        if let Ok(mut cur) = self.app.state::<SoundState>().settings.lock() {
            *cur = s;
        }
    }
    fn auto_update(&mut self, on: bool) {
        self.app.state::<updates::Updates>().auto.store(on, std::sync::atomic::Ordering::SeqCst);
    }
    fn autostart(&mut self, on: bool) {
        use tauri_plugin_autostart::ManagerExt;
        let a = self.app.autolaunch();
        let r = if on { a.enable() } else { a.disable() };
        if let Err(e) = r {
            eprintln!("start at login: {e}");
        }
    }
}

type AppController = Mutex<controller::Controller<AppTargets>>;

#[tauri::command]
fn get_settings(ctl: tauri::State<'_, AppController>) -> Result<settings::Settings, String> {
    ctl.lock().map(|c| c.current().clone()).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_settings(ctl: tauri::State<'_, AppController>, mut settings: settings::Settings) -> Result<(), String> {
    let mut c = ctl.lock().map_err(|e| e.to_string())?;
    // The pages never edit hooks_wanted and may hold an older copy: keep the app's.
    settings.hooks_wanted = c.current().hooks_wanted.clone();
    c.apply(settings).map_err(|e| e.to_string())
}

// Commands that run wsl.exe are `async`: off the main thread, so the tray and windows never freeze.

/// Hook rows for the Sources pane and the wizard.
#[tauri::command(async)]
fn hook_rows(app: AppHandle) -> Vec<hooks::HookRow> {
    let ctl = app.state::<AppController>();
    let selected = ctl.lock().map(|c| c.current().sources.wsl_distros.clone()).unwrap_or_default();
    hooks::rows(&hooks::real_env(), &selected, &hooks::running_distros())
}

#[tauri::command(async)]
fn hook_action(app: AppHandle, id: String, action: String) -> hooks::HookRow {
    let action = hooks::parse_action(&action);
    let row = hooks::act(&hooks::real_env(), &id, action, &hooks::running_distros());
    // Remember what the person installed, so hooks that go missing can be offered back.
    if let Ok(mut c) = app.state::<AppController>().lock() {
        let wanted = hooks::wanted_after(&c.current().hooks_wanted, &id, &action, &row.status);
        if wanted != c.current().hooks_wanted {
            let mut s = c.current().clone();
            s.hooks_wanted = wanted;
            let _ = c.apply(s);
        }
    }
    row
}

/// Opens (or focuses) the Settings window.
#[tauri::command]
fn open_settings(app: AppHandle) {
    show_settings(&app);
}

fn show_settings(app: &AppHandle) {
    show_settings_on(app, None);
}

/// Opens Settings, optionally on a given pane ("general", "light", "sources").
fn show_settings_on(app: &AppHandle, pane: Option<&str>) {
    if let Some(w) = app.get_webview_window("settings") {
        // Opened again (not just brought forward): default width, and the page fits the height.
        if !w.is_visible().unwrap_or(true) {
            if let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) {
                let size = size.to_logical::<f64>(scale);
                if let Some(state) = app.try_state::<settings_fit::FitState>() {
                    if let Ok(mut fit) = state.0.lock() {
                        fit.reopen(settings_fit::WIDTH, size.height);
                    }
                }
                let _ = w.set_size(tauri::LogicalSize::new(settings_fit::WIDTH, size.height));
            }
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        let _ = tauri::Emitter::emit_to(app, "settings", "settings-opened", serde_json::json!({ "pane": pane }));
    }
}

/// The Settings page asks for the height its pane needs; the window follows
/// until the person resizes it (`settings_fit`).
#[tauri::command]
fn fit_settings(window: tauri::WebviewWindow, state: tauri::State<'_, settings_fit::FitState>, height: f64) {
    let (Ok(scale), Ok(pos), Ok(inner), Ok(outer)) =
        (window.scale_factor(), window.outer_position(), window.inner_size(), window.outer_size())
    else {
        return;
    };
    let inner = inner.to_logical::<f64>(scale);
    let frame = outer.to_logical::<f64>(scale).height - inner.height; // title bar on Windows
    let top = pos.to_logical::<f64>(scale).y;
    // Room from the window's top to the bottom of its screen's usable area.
    let room = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let area = m.work_area();
            (area.position.y as f64 + area.size.height as f64) / m.scale_factor() - top - frame - 16.0
        })
        .unwrap_or(f64::MAX);
    let Ok(mut fit) = state.0.lock() else { return };
    let Some(h) = fit.height_for(height, room) else { return };
    if (h - inner.height).abs() < 1.0 {
        return;
    }
    fit.expect(inner.width, h);
    drop(fit);
    let _ = window.set_size(tauri::LogicalSize::new(inner.width, h));
    // macOS keeps a window's bottom edge when resizing: keep the top (and the tabs) still.
    #[cfg(target_os = "macos")]
    let _ = window.set_position(pos);
}

/// Spec §5.4: re-check hooks after start; if some need repair, offer it (open Sources).
fn offer_hook_repair(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        let (selected, wanted) = app
            .state::<AppController>()
            .lock()
            .map(|c| (c.current().sources.wsl_distros.clone(), c.current().hooks_wanted.clone()))
            .unwrap_or_default();
        let (env, running) = (hooks::real_env(), hooks::running_distros());
        let rows = hooks::rows(&env, &selected, &running);
        // Hooks installed before this was tracked count as wanted.
        let seeded = hooks::seed_wanted(&wanted, &rows);
        // An update that adds a hook upgrades the older set quietly, where hooks are wanted.
        let rows = hooks::upgrade_outdated(&env, rows, &seeded, &running);
        if seeded != wanted {
            if let Ok(mut c) = app.state::<AppController>().lock() {
                let mut s = c.current().clone();
                s.hooks_wanted = seeded.clone();
                let _ = c.apply(s);
            }
        }
        if hooks::needs_attention(&rows, &seeded) {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || show_settings_on(&a, Some("sources")));
        }
    });
}

#[tauri::command(async)]
fn detect_env() -> detect::Environment {
    detect::environment()
}

#[tauri::command]
fn hide_wizard(app: AppHandle) {
    app.state::<wizard_close::CloseGuard>().reset();
    if let Some(w) = app.get_webview_window("wizard") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn get_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn light_status(state: tauri::State<'_, PopoverState>) -> LightStatus {
    state.light.lock().map(|l| *l).unwrap_or(LightStatus::NotConnected)
}

/// WSL distros for the Sources pane: every installed one (except Docker's), and whether it runs.
#[tauri::command(async)]
fn wsl_distros() -> Vec<serde_json::Value> {
    let running = hooks::running_distros();
    hooks::all_distros()
        .into_iter()
        .map(|name| serde_json::json!({ "running": running.contains(&name), "name": name }))
        .collect()
}

/// Lets the exit handler turn the light off.
struct ShutdownLight(Mutex<Sender<LightCommand>>);

#[tauri::command]
fn test_light(light: tauri::State<'_, ShutdownLight>) {
    if let Ok(tx) = light.0.lock() {
        let _ = tx.send(LightCommand::Test);
    }
}

/// The engine's real outputs.
struct AppSinks {
    light: Sender<LightCommand>,
    tray: tray::TraySink,
    app: AppHandle,
    sound: Sender<sound::Request>,
    sound_settings: Arc<Mutex<sound::SoundSettings>>,
}

impl Sinks for AppSinks {
    fn light(&mut self, rgb: Option<[u8; 3]>) {
        let _ = self.light.send(LightCommand::Set(rgb));
    }
    fn tray(&mut self, view: &TrayView) {
        self.tray.show(view);
    }
    fn popover(&mut self, view: &TrayView) {
        popover::show_view(&self.app, view);
    }
    fn alert(&mut self, status: aitl_core::Status) {
        let settings = self.sound_settings.lock().map(|s| *s).unwrap_or_default();
        if let Some((name, gain)) = sound::to_play(&settings, status) {
            let _ = self.sound.send(sound::Request { sound: name, gain, interrupt: false });
        }
    }
}

/// The sound player's queue and the live sound settings (shared with the engine's alerts).
struct SoundState {
    tx: Mutex<Sender<sound::Request>>,
    settings: Arc<Mutex<sound::SoundSettings>>,
}

/// Settings → ▶: plays `sound` at `volume` percent now, interrupting any sound (even if muted).
#[tauri::command]
fn preview_sound(state: tauri::State<'_, SoundState>, sound: sound::SoundName, volume: u8) {
    if let Ok(tx) = state.tx.lock() {
        let _ = tx.send(sound::Request { sound, gain: f32::from(volume.min(100)) / 100.0, interrupt: true });
    }
}

/// A second launch (or, on macOS, clicking the app while it runs) opens the popover.
fn show_popover_if_hidden(app: &AppHandle) {
    let hidden = app.get_webview_window("popover").map(|w| !w.is_visible().unwrap_or(false)).unwrap_or(false);
    if hidden {
        popover::toggle(app, None);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = hook_mode::hook_mode(&args) {
        std::process::exit(code);
    }
    if let Some(code) = hook_mode::admin_mode(&args) {
        std::process::exit(code);
    }

    // Single instance first: a second launch opens the popover instead of a second app.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // macOS calls this off the main thread; window work must happen on it.
            let a = app.clone();
            let _ = app.run_on_main_thread(move || show_popover_if_hidden(&a));
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_positioner::init());
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let app = builder
        .invoke_handler(tauri::generate_handler![
            popover::dismiss_all,
            popover::current_view,
            popover::resize,
            popover::os_style,
            get_settings,
            set_settings,
            hook_rows,
            hook_action,
            open_settings,
            get_version,
            light_status,
            wsl_distros,
            test_light,
            detect_env,
            hide_wizard,
            updates::update_status,
            updates::check_updates,
            updates::install_update,
            updates::open_release_notes,
            preview_sound,
            fit_settings
        ])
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

            // Settings: saved file, or detected defaults on first run.
            let path = app.path().app_config_dir()?.join("settings.json");
            let (current, _outcome) = settings::load(&path, &defaults::detect());
            let first_run = !current.wizard_done;
            let sources = settings::to_sources(&current);
            let config = settings::to_core(&current);
            let left = Arc::new(Mutex::new(current.left_click));

            // Left click: show the popover or dismiss, per the setting.
            let (left_for_tray, tx_for_tray) = (left.clone(), tx.clone());
            let on_left_click = move |app: &AppHandle, rect: Option<tauri::Rect>| {
                match left_for_tray.lock().map(|l| *l).unwrap_or(settings::LeftClick::ShowSessions) {
                    settings::LeftClick::ShowSessions => popover::toggle(app, rect),
                    settings::LeftClick::DismissAll => {
                        let _ = tx_for_tray.send(Input::Core(aitl_core::Message::DismissAll));
                    }
                }
            };
            let icon = tray::build_tray(&handle, tx.clone(), on_left_click, |app| popover::toggle(app, None), show_settings)?;
            // First run: the wizard. Closing it early saves what was chosen (the page does it).
            app.manage(wizard_close::CloseGuard::default());
            if let Some(w) = app.get_webview_window("wizard") {
                let w2 = w.clone();
                w.on_window_event(move |e| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                        api.prevent_close();
                        match w2.app_handle().state::<wizard_close::CloseGuard>().on_close_requested() {
                            wizard_close::CloseAction::AskPage => {
                                let _ = tauri::Emitter::emit_to(&w2, "wizard", "wizard-closing", ());
                            }
                            wizard_close::CloseAction::HideNow => {
                                let _ = w2.hide();
                            }
                        }
                    }
                });
                if first_run {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            // Settings and the wizard: dark "Signal" look over the OS material.
            for label in ["settings", "wizard"] {
                if let Some(w) = app.get_webview_window(label) {
                    let _ = w.set_theme(Some(tauri::Theme::Dark));
                    material::apply(&w, material::SIGNAL);
                }
            }
            // Closing Settings hides it, so it can be opened again.
            if let Some(w) = app.get_webview_window("settings") {
                let w2 = w.clone();
                w.on_window_event(move |e| match e {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                    // A size the app didn't ask for: the person resized it, so stop fitting.
                    tauri::WindowEvent::Resized(size) if w2.is_visible().unwrap_or(false) => {
                        let size = size.to_logical::<f64>(w2.scale_factor().unwrap_or(1.0));
                        if let Some(state) = w2.try_state::<settings_fit::FitState>() {
                            if let Ok(mut fit) = state.0.lock() {
                                fit.resized(size.width, size.height);
                            }
                        }
                    }
                    _ => {}
                });
            }
            app.manage(updates::Updates::new(current.auto_update));
            app.manage(settings_fit::FitState::default());
            // Sound alerts: the player thread, seeded with the saved settings.
            app.manage(SoundState { tx: Mutex::new(sound::spawn_player()), settings: Arc::new(Mutex::new(current.sound)) });
            let mut ctl = controller::Controller::new(current, AppTargets { tx: tx.clone(), app: handle.clone(), left }, path);
            ctl.sync_platform();
            app.manage(Mutex::new(ctl));
            offer_hook_repair(handle.clone());
            updates::start(handle.clone());
            popover::watch_light(handle.clone());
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
            let sound_state = app.state::<SoundState>();
            let sinks = AppSinks {
                light: light_tx,
                tray: tray::TraySink { icon, state: tray::TrayState::default() },
                app: handle,
                sound: sound_state.tx.lock().map(|t| t.clone()).expect("sound queue"),
                sound_settings: sound_state.settings.clone(),
            };
            std::thread::spawn(move || run_engine(config, rx, sinks, now_ms));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("build Tally Light");

    app.run(|app, event| match event {
        // A tray app keeps running with its popover hidden; only "Quit" exits.
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        // macOS: double-clicking the running app sends "reopen" instead of a second launch.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_popover_if_hidden(app),
        // Quitting: stop the sources (WSL relays included) and turn the light off.
        RunEvent::Exit => {
            if let Some(hub) = app.state::<Mutex<Option<aitl_sources::hub::Hub>>>().lock().ok().and_then(|mut h| h.take()) {
                hub.stop();
            }
            if let Ok(tx) = app.state::<ShutdownLight>().0.lock() {
                let _ = tx.send(LightCommand::Set(None));
            }
            std::thread::sleep(std::time::Duration::from_millis(300)); // let the light thread write "off"
        }
        _ => {}
    });
}
