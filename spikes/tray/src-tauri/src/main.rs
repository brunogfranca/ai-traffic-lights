//! Throwaway spike: tray icon + native menu + "Show sessions" popover with
//! platform materials. Logs every tray event to stdout.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WebviewWindow, WindowEvent};
use tauri_plugin_positioner::{Position, WindowExt};

/// After the popover hides on blur, ignore tray clicks for this long, so the
/// click that caused the blur doesn't immediately reopen it.
const REOPEN_GUARD_MS: u64 = 250;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

fn apply_material(w: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        let r = window_vibrancy::apply_mica(w, None);
        println!("apply_mica -> {r:?}");
        if r.is_err() {
            println!("apply_acrylic -> {:?}", window_vibrancy::apply_acrylic(w, Some((243, 243, 243, 200))));
        }
    }
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_liquid_glass, apply_vibrancy, NSGlassEffectViewStyle, NSVisualEffectMaterial};
        let r = apply_liquid_glass(w, NSGlassEffectViewStyle::Regular, None, Some(18.0));
        println!("apply_liquid_glass -> {r:?}");
        if r.is_err() {
            let v = apply_vibrancy(w, NSVisualEffectMaterial::Popover, None, Some(18.0));
            println!("apply_vibrancy(Popover) -> {v:?}");
        }
    }
}

/// macOS: let the popover appear over full-screen apps and on every Space.
/// Tauri's own setting only adds CanJoinAllSpaces; full screen also needs
/// FullScreenAuxiliary and a level above normal windows.
#[cfg(target_os = "macos")]
fn float_over_fullscreen(w: &WebviewWindow) {
    use objc2_app_kit::{NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior};
    let Ok(ptr) = w.ns_window() else { return println!("ns_window unavailable") };
    // SAFETY: Tauri hands out the live NSWindow; setup runs on the main thread.
    let win: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
    let behaviour = win.collectionBehavior()
        | NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary;
    win.setCollectionBehavior(behaviour);
    win.setLevel(NSStatusWindowLevel);
    println!("float_over_fullscreen: behaviour={:?} level={}", win.collectionBehavior(), win.level());
}

fn toggle(w: &WebviewWindow, hidden_at: &AtomicU64) {
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    let since_hide = now_ms().saturating_sub(hidden_at.load(Ordering::SeqCst));
    if since_hide < REOPEN_GUARD_MS {
        println!("guard: ignored reopen {since_hide} ms after blur-hide");
        return;
    }
    // TrayCenter sits above a bottom taskbar (flips below a top one); the
    // constrained variant keeps the window inside the screen.
    println!("move_window_constrained -> {:?}", w.move_window_constrained(Position::TrayCenter));
    let _ = w.show();
    let _ = w.set_focus();
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_positioner::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory); // no Dock icon

            let popover = app.get_webview_window("popover").expect("popover window");
            apply_material(&popover);
            #[cfg(target_os = "macos")]
            float_over_fullscreen(&popover);

            let hidden_at = Arc::new(AtomicU64::new(0));
            let h = hidden_at.clone();
            let p = popover.clone();
            popover.on_window_event(move |e| {
                if let WindowEvent::Focused(false) = e {
                    if p.is_visible().unwrap_or(false) {
                        let _ = p.hide();
                        h.store(now_ms(), Ordering::SeqCst);
                        println!("blur -> hidden");
                    }
                }
            });

            let show = MenuItem::with_id(app, "show", "Show sessions", true, None::<&str>)?;
            let dismiss = MenuItem::with_id(app, "dismiss", "Dismiss all", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
            let updates = MenuItem::with_id(app, "updates", "Check for updates", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &dismiss, &sep, &settings, &updates, &quit])?;

            let icons: Vec<Image<'static>> = [
                &include_bytes!("../icons/red.png")[..],
                include_bytes!("../icons/green.png"),
                include_bytes!("../icons/yellow.png"),
                include_bytes!("../icons/grey.png"),
            ]
            .iter()
            .map(|b| Image::from_bytes(b).expect("png").to_owned())
            .collect();

            let pop_menu = popover.clone();
            let ha_menu = hidden_at.clone();
            let pop_click = popover.clone();
            let ha_click = hidden_at.clone();
            let tray = TrayIconBuilder::with_id("main")
                .icon(icons[0].clone())
                .tooltip("Tray Spike: 1 session needs you")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, ev| {
                    println!("menu: {}", ev.id().as_ref());
                    match ev.id().as_ref() {
                        "show" => toggle(&pop_menu, &ha_menu),
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .on_tray_icon_event(move |tray, ev| {
                    tauri_plugin_positioner::on_tray_event(tray.app_handle(), &ev);
                    println!("tray event: {ev:?}");
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        toggle(&pop_click, &ha_click);
                    }
                })
                .build(app)?;

            // Prove live icon updates: cycle colours every 2 s for 10 minutes.
            std::thread::spawn(move || {
                let start = Instant::now();
                for i in 1.. {
                    std::thread::sleep(Duration::from_secs(2));
                    if tray.set_icon(Some(icons[i % icons.len()].clone())).is_err()
                        || start.elapsed() > Duration::from_secs(600)
                    {
                        break;
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("run tray spike");
}
