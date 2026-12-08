//! The "Show sessions" popover window: placement, materials, hiding, and the
//! commands its page calls. Follows the Plan 1 spike (docs/superpowers/spikes/tray.md).

use crate::engine::Input;
use crate::light::luxafor::LightStatus;
use aitl_core::{Message, TrayView};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, Rect, State, WebviewWindow};
use tauri_plugin_positioner::{Position, WindowExt};

/// After a blur-hide, ignore tray clicks for this long (the click that caused
/// the blur would otherwise reopen it; measured 73–87 ms on Windows).
const REOPEN_GUARD_MS: u64 = 250;
const LABEL: &str = "popover";

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Shared with the page's commands and the engine's popover sink.
pub struct PopoverState {
    pub tx: Mutex<Sender<Input>>,
    pub last: Mutex<Option<Value>>,
    pub light: Arc<Mutex<LightStatus>>,
    pub hidden_at: AtomicU64,
    /// The tray icon's last click rect, so "Show sessions" from the menu can place the
    /// popover below the icon on macOS too.
    pub tray_rect: Mutex<Option<Rect>>,
}

/// What the page renders: the view plus the light's status.
pub fn payload(view: &TrayView, light: LightStatus) -> Value {
    json!({ "view": view, "light_status": light })
}

/// Engine sink: remember the latest payload and push it to the page.
pub fn show_view(app: &AppHandle, view: &TrayView) {
    let state = app.state::<PopoverState>();
    let light = state.light.lock().map(|l| *l).unwrap_or(LightStatus::NotConnected);
    let p = payload(view, light);
    if let Ok(mut last) = state.last.lock() {
        *last = Some(p.clone());
    }
    let _ = app.emit_to(LABEL, "view", p);
}

#[tauri::command]
pub fn dismiss_all(state: State<'_, PopoverState>) {
    if let Ok(tx) = state.tx.lock() {
        let _ = tx.send(Input::Core(Message::DismissAll));
    }
}

/// The last payload with the light's status as it is now. The engine only sends a
/// view when sessions change, so the status inside it can be stale (e.g. the light
/// connected after the last view: the popover would show it as off forever).
pub fn with_live_light(mut last: Value, light: LightStatus) -> Value {
    if let Some(obj) = last.as_object_mut() {
        obj.insert("light_status".into(), json!(light));
    }
    last
}

/// Remembers the light's last status so only real changes are pushed to the popover.
#[derive(Default)]
pub struct LightWatch(Option<LightStatus>);

impl LightWatch {
    /// True if `s` differs from the last status seen (the first one counts as a change).
    pub fn update(&mut self, s: LightStatus) -> bool {
        let changed = self.0 != Some(s);
        self.0 = Some(s);
        changed
    }
}

/// Sends the popover its last view with the light's live status (nothing before the first view).
pub fn push_current(app: &AppHandle) {
    let state = app.state::<PopoverState>();
    let light = state.light.lock().map(|l| *l).unwrap_or(LightStatus::NotConnected);
    let last = state.last.lock().ok().and_then(|l| l.clone());
    if let Some(v) = last {
        let _ = app.emit_to(LABEL, "view", with_live_light(v, light));
    }
}

/// Pushes a fresh view whenever the light connects, disconnects or starts fighting
/// the Luxafor app (checked every second; cheap: it only reads a shared value).
pub fn watch_light(app: AppHandle) {
    std::thread::spawn(move || {
        let mut watch = LightWatch::default();
        loop {
            let s = app.state::<PopoverState>().light.lock().map(|l| *l).unwrap_or(LightStatus::NotConnected);
            if watch.update(s) {
                push_current(&app);
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

#[tauri::command]
pub fn current_view(state: State<'_, PopoverState>) -> Option<Value> {
    let light = state.light.lock().map(|l| *l).unwrap_or(LightStatus::NotConnected);
    state.last.lock().ok().and_then(|l| l.clone()).map(|v| with_live_light(v, light))
}

/// The page reports its content height; the window follows (no empty space).
#[tauri::command]
pub fn resize(window: WebviewWindow, height: f64) {
    let _ = window.set_size(tauri::LogicalSize::new(320.0, height.clamp(60.0, 600.0)));
    // Growing while open above a bottom taskbar would push the bottom off screen:
    // re-anchor. (On macOS the popover hangs below the menu bar, so growing down is fine.)
    #[cfg(not(target_os = "macos"))]
    if window.is_visible().unwrap_or(false) {
        let _ = window.move_window_constrained(Position::TrayCenter);
    }
}

/// "mac", "win" (Windows 11, Mica) or "win10" (solid background).
#[tauri::command]
pub fn os_style() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if windows_11() {
        "win"
    } else {
        "win10"
    }
}

/// The Windows build number (e.g. 26100), asked once without a console window; 0 if unknown.
#[cfg(windows)]
pub(crate) fn windows_build() -> u32 {
    use std::os::windows::process::CommandExt;
    use std::sync::OnceLock;
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        let out = std::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(0x0800_0000).output();
        out.ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).split('.').nth(2).and_then(|b| b.trim_end_matches(']').trim().parse::<u32>().ok()))
            .unwrap_or(0)
    })
}

/// Windows 11 reports build 22000 or later.
#[cfg(windows)]
fn windows_11() -> bool {
    windows_build() >= 22000
}

#[cfg(not(windows))]
fn windows_11() -> bool {
    false
}

/// macOS major version from `sw_vers` (Liquid Glass needs 26+).
#[cfg(target_os = "macos")]
pub(crate) fn macos_major() -> u32 {
    std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).split('.').next().and_then(|m| m.trim().parse().ok()))
        .unwrap_or(0)
}

/// The panel class lives in its own module: the macro imports names (such as
/// `Message`) that would clash with ours.
#[cfg(target_os = "macos")]
#[allow(clippy::unused_unit)] // the tauri_panel! event syntax spells out `-> ()`
mod mac_panel {
    tauri_nspanel::tauri_panel! {
        panel!(PopoverPanel {
            config: {
                can_become_key_window: true,
                is_floating_panel: true
            }
        })

        panel_event!(PopoverEvents {
            window_did_resign_key(notification: &NSNotification) -> ()
        })
    }

    use super::{now_ms, PopoverState, LABEL};
    use std::sync::atomic::Ordering;
    use tauri::{Manager, WebviewWindow};

    /// macOS: a non-activating NSPanel is the only way to show over full-screen apps.
    pub fn make_panel(w: &WebviewWindow) {
        use tauri_nspanel::{CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt};
        let Ok(panel) = w.to_panel::<PopoverPanel>() else { return };
        panel.set_level(PanelLevel::Status.value());
        let _ = panel.add_style_mask(StyleMask::empty().nonactivating_panel().into());
        panel.set_collection_behavior(CollectionBehavior::new().full_screen_auxiliary().can_join_all_spaces().into());
        let handler = PopoverEvents::new();
        let app = w.app_handle().clone();
        handler.window_did_resign_key(move |_| {
            if let Ok(p) = app.get_webview_panel(LABEL) {
                if p.is_visible() {
                    p.hide();
                    app.state::<PopoverState>().hidden_at.store(now_ms(), Ordering::SeqCst);
                }
            }
        });
        panel.set_event_handler(Some(handler.as_ref()));
        std::mem::forget(handler); // the delegate must live as long as the app
    }
}

pub fn setup_popover(app: &AppHandle) -> tauri::Result<()> {
    let w = app.get_webview_window(LABEL).ok_or(tauri::Error::WindowNotFound)?;
    let _ = w.set_theme(Some(tauri::Theme::Dark)); // the popover is always dark (Signal look)
    crate::material::apply(&w, crate::material::POPOVER);
    crate::material::round_corners(&w);
    #[cfg(target_os = "macos")]
    mac_panel::make_panel(&w);
    let w2 = w.clone();
    #[cfg(not(target_os = "macos"))]
    let app2 = app.clone();
    w.on_window_event(move |e| match e {
        // Alt+F4 / close: hide instead, so the popover keeps working.
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = w2.hide();
        }
        #[cfg(not(target_os = "macos"))]
        tauri::WindowEvent::Focused(false) if w2.is_visible().unwrap_or(false) => {
            let _ = w2.hide();
            app2.state::<PopoverState>().hidden_at.store(now_ms(), Ordering::SeqCst);
        }
        _ => {}
    });
    Ok(())
}

/// Left click on the tray (or "Show sessions"): open next to the icon, or close.
pub fn toggle(app: &AppHandle, click_rect: Option<Rect>) {
    let Some(w) = app.get_webview_window(LABEL) else { return };
    let state = app.state::<PopoverState>();
    // A tray click carries the icon's rect; the menu's "Show sessions" reuses the last one.
    let click_rect = match click_rect {
        Some(r) => {
            if let Ok(mut last) = state.tray_rect.lock() {
                *last = Some(r);
            }
            Some(r)
        }
        None => state.tray_rect.lock().ok().and_then(|l| *l),
    };
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::ManagerExt;
        if let Ok(p) = app.get_webview_panel(LABEL) {
            if p.is_visible() {
                p.hide();
                return;
            }
            push_current(app); // opens with the light's live status
            if now_ms().saturating_sub(state.hidden_at.load(Ordering::SeqCst)) < REOPEN_GUARD_MS {
                return;
            }
            let _ = w.move_window_constrained(Position::TrayCenter);
            // The positioner puts the window over the icon on macOS: move it just below.
            if let (Some(rect), Ok(pos), Ok(sf)) = (click_rect, w.outer_position(), w.scale_factor()) {
                let r = rect.position.to_physical::<i32>(sf);
                let s = rect.size.to_physical::<i32>(sf);
                let _ = w.set_position(tauri::PhysicalPosition { x: pos.x, y: r.y + s.height });
            }
            p.show_and_make_key();
            return;
        }
    }
    let _ = click_rect;
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    if now_ms().saturating_sub(state.hidden_at.load(Ordering::SeqCst)) < REOPEN_GUARD_MS {
        return;
    }
    push_current(app); // opens with the light's live status
    // Above a bottom taskbar (below a top one), kept on screen.
    let _ = w.move_window_constrained(Position::TrayCenter);
    let _ = w.show();
    let _ = w.set_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_watch_reports_only_changes() {
        let mut w = LightWatch::default();
        assert!(w.update(LightStatus::NotConnected), "first look counts as a change");
        assert!(!w.update(LightStatus::NotConnected));
        assert!(w.update(LightStatus::Connected), "plugged in");
        assert!(!w.update(LightStatus::Connected));
        assert!(w.update(LightStatus::AlsoControlledByLuxaforApp));
    }

    #[test]
    fn current_payload_uses_live_light_status() {
        let view = aitl_core::TrayView { headline: aitl_core::Headline::AllQuiet, rows: vec![] };
        let stale = payload(&view, LightStatus::NotConnected);
        let fresh = with_live_light(stale, LightStatus::Connected);
        assert_eq!(fresh["light_status"], "Connected");
        assert_eq!(fresh["view"]["headline"], "AllQuiet", "the view itself is unchanged");
    }
}
