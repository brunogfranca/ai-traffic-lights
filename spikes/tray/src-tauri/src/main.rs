//! Throwaway spike: tray icon + native menu + "Show sessions" popover with
//! platform materials. Logs every tray event to stdout.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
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

/// Bottom edge (physical px) of the tray icon from the last click; -1 if unknown.
/// macOS: the positioner puts the window's top at the icon's top (covering it),
/// so we move it just below the icon instead.
static TRAY_BOTTOM: AtomicI64 = AtomicI64::new(-1);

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

// macOS: the popover becomes a non-activating NSPanel, which (unlike a plain
// window with FullScreenAuxiliary, tried first) can appear over another app's
// full-screen Space.
#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
fn make_panel(w: &WebviewWindow, hidden_at: Arc<AtomicU64>) {
    use tauri_nspanel::{CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt};
    let panel = w.to_panel::<PopoverPanel>().expect("to_panel");
    panel.set_level(PanelLevel::Status.value());
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .expect("nonactivating style");
    panel.set_collection_behavior(CollectionBehavior::new().full_screen_auxiliary().can_join_all_spaces().into());
    let handler = PopoverEvents::new();
    let app = w.app_handle().clone();
    handler.window_did_resign_key(move |_| {
        if let Ok(p) = app.get_webview_panel("popover") {
            if p.is_visible() {
                p.hide();
                hidden_at.store(now_ms(), Ordering::SeqCst);
                println!("panel resigned key -> hidden");
            }
        }
    });
    panel.set_event_handler(Some(handler.as_ref()));
    std::mem::forget(handler); // keep the delegate alive for the app's lifetime (spike)
    println!("make_panel: done");
}

fn toggle(w: &WebviewWindow, hidden_at: &AtomicU64) {
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::ManagerExt;
        if let Ok(p) = w.app_handle().get_webview_panel("popover") {
            if p.is_visible() {
                p.hide();
                return;
            }
            let since_hide = now_ms().saturating_sub(hidden_at.load(Ordering::SeqCst));
            if since_hide < REOPEN_GUARD_MS {
                println!("guard: ignored reopen {since_hide} ms after hide");
                return;
            }
            println!("move_window_constrained -> {:?}", w.move_window_constrained(Position::TrayCenter));
            let bottom = TRAY_BOTTOM.load(Ordering::SeqCst);
            if let (true, Ok(pos)) = (bottom >= 0, w.outer_position()) {
                let below = tauri::PhysicalPosition { x: pos.x, y: bottom as i32 };
                println!("below icon -> {below:?}: {:?}", w.set_position(below));
            }
            p.show_and_make_key();
            return;
        }
    }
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
        .plugin(tauri_nspanel_plugin())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory); // no Dock icon

            let popover = app.get_webview_window("popover").expect("popover window");
            let hidden_at = Arc::new(AtomicU64::new(0));
            apply_material(&popover);
            #[cfg(target_os = "macos")]
            make_panel(&popover, hidden_at.clone());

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
                    if let TrayIconEvent::Click { rect, .. } = &ev {
                        let sf = pop_click.scale_factor().unwrap_or(1.0);
                        let p = rect.position.to_physical::<i32>(sf);
                        let sz = rect.size.to_physical::<i32>(sf);
                        TRAY_BOTTOM.store((p.y + sz.height) as i64, Ordering::SeqCst);
                    }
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

/// tauri-nspanel's plugin on macOS; a no-op plugin elsewhere.
#[cfg(target_os = "macos")]
fn tauri_nspanel_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_nspanel::init()
}
#[cfg(not(target_os = "macos"))]
fn tauri_nspanel_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("nspanel-noop").build()
}
