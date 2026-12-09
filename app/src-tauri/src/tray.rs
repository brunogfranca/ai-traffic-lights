//! Tray / menu-bar icon: the Tally Light i (drawn by `tray_art`), tooltip and the native menu.
//!
//! Off (All quiet) is the plain i. On macOS it is a template image, so the system colours
//! it for the menu bar. Lit, the dot glows red, green or amber; the stem is white or black
//! to match the bar: on macOS from the status item's real appearance (on macOS 26 it
//! follows the wallpaper, not only dark mode), on Windows from the taskbar's theme.

use crate::engine::Input;
use crate::tray_art::{i_rgba, Ink};
use aitl_core::{Headline, Message, TrayView};
use std::sync::mpsc::Sender;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Rect};

/// Icon size in pixels and the empty margin on each side (fraction of the size).
/// Windows: 32 px, crisp at 100–200% scaling. macOS: 44 px is the 22 pt menu-bar box at 2x;
/// the design is 18 pt, so 2 pt of margin each side.
#[cfg(target_os = "macos")]
const ICON: (u32, f32) = (44, 2.0 / 22.0);
#[cfg(not(target_os = "macos"))]
const ICON: (u32, f32) = (32, 0.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayColour {
    Red,
    Green,
    Amber,
    Grey,
}

/// The icon follows the headline, at full strength (the light may be dimmed).
pub fn icon_for(h: &Headline) -> TrayColour {
    match h {
        Headline::NeedsYou { .. } => TrayColour::Red,
        Headline::YourMove { .. } => TrayColour::Green,
        Headline::AllWorking { .. } => TrayColour::Amber,
        Headline::AllQuiet => TrayColour::Grey,
    }
}

pub fn tooltip_for(h: &Headline) -> String {
    let what = match h {
        Headline::NeedsYou { name } => format!("Needs you ({name})"),
        Headline::YourMove { name } => format!("Your move ({name})"),
        Headline::AllWorking { count } => format!("All working ({count})"),
        Headline::AllQuiet => "All quiet".to_string(),
    };
    format!("Tally Light: {what}")
}

/// The stem colour for a bar: black on a light bar, white on a dark one.
pub fn ink_for(light_bar: bool) -> Ink {
    if light_bar {
        Ink::Black
    } else {
        Ink::White
    }
}

fn image(c: TrayColour, ink: Ink) -> Image<'static> {
    let (px, inset) = ICON;
    Image::new_owned(i_rgba(c, ink, px, inset), px, px)
}

/// Windows: the taskbar is light when "Choose your default Windows mode" is Light.
#[cfg(windows)]
fn platform_ink() -> Ink {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let name: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let (mut data, mut size) = (0u32, 4u32);
    // SAFETY: both strings are NUL-terminated UTF-16; data and size point to valid u32s.
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(),
            (&mut data as *mut u32).cast(), &mut size)
    };
    ink_for(rc == 0 && data == 1)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_ink() -> Ink {
    Ink::White
}

/// macOS: is the status item drawn on a light menu bar? Runs on the main thread.
#[cfg(target_os = "macos")]
fn menu_bar_is_light(item: &objc2_app_kit::NSStatusItem) -> Option<bool> {
    use objc2_app_kit::{NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua};
    let mtm = objc2::MainThreadMarker::new()?;
    let button = item.button(mtm)?;
    // SAFETY: AppKit's constant appearance names, valid for the life of the process.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let names = objc2_foundation::NSArray::from_slice(&[light, dark]);
    let best = button.effectiveAppearance().bestMatchFromAppearancesWithNames(&names)?;
    Some(best.isEqualToString(light))
}

/// Shows colour `c` on the tray icon.
fn apply_icon(icon: &TrayIcon, c: TrayColour) {
    #[cfg(target_os = "macos")]
    {
        if c == TrayColour::Grey {
            let _ = icon.set_icon_templated(Some(image(c, Ink::Black)));
        } else {
            let light = icon
                .with_inner_tray_icon(|t| t.ns_status_item().and_then(|item| menu_bar_is_light(&item)))
                .ok()
                .flatten()
                .unwrap_or(false);
            let _ = icon.set_icon(Some(image(c, ink_for(light))));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = icon.set_icon(Some(image(c, platform_ink())));
    }
}

/// Remembers what the tray shows, so unchanged views don't touch the OS.
#[derive(Default)]
pub struct TrayState {
    last: Option<(TrayColour, String)>,
}

impl TrayState {
    /// The new (colour, tooltip) if it differs from what is shown.
    pub fn changed(&mut self, view: &TrayView) -> Option<(TrayColour, String)> {
        let now = (icon_for(&view.headline), tooltip_for(&view.headline));
        if self.last.as_ref() == Some(&now) {
            return None;
        }
        self.last = Some(now.clone());
        Some(now)
    }
}

/// Applies views to the real tray icon.
pub struct TraySink {
    pub icon: TrayIcon,
    pub state: TrayState,
}

impl TraySink {
    pub fn show(&mut self, view: &TrayView) {
        if let Some((colour, tooltip)) = self.state.changed(view) {
            apply_icon(&self.icon, colour);
            let _ = self.icon.set_tooltip(Some(tooltip));
        }
    }
}

/// Builds the tray: right click = native menu; left click = `on_left_click`
/// (toggles the popover; Plan 4b makes this configurable).
pub fn build_tray(
    app: &AppHandle,
    tx: Sender<Input>,
    on_left_click: impl Fn(&AppHandle, Option<Rect>) + Send + Sync + 'static,
    on_show_sessions: impl Fn(&AppHandle) + Send + Sync + 'static,
    on_settings: impl Fn(&AppHandle) + Send + Sync + 'static,
) -> tauri::Result<TrayIcon> {
    let show = MenuItem::with_id(app, "show", "Show sessions", true, None::<&str>)?;
    let dismiss = MenuItem::with_id(app, "dismiss", "Dismiss all", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let updates = MenuItem::with_id(app, "updates", "Check for updates", false, None::<&str>)?; // Plan 5
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &dismiss, &sep, &settings, &updates, &quit])?;
    let menu_tx = tx.clone();
    let builder = TrayIconBuilder::with_id("main");
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(image(TrayColour::Grey, Ink::Black));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(image(TrayColour::Grey, platform_ink()));
    builder
        .tooltip(tooltip_for(&Headline::AllQuiet))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "show" => on_show_sessions(app),
            "settings" => on_settings(app),
            "dismiss" => {
                let _ = menu_tx.send(Input::Core(Message::DismissAll));
            }
            "quit" => {
                let _ = menu_tx.send(Input::Quit);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, ev| {
            tauri_plugin_positioner::on_tray_event(tray.app_handle(), &ev);
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = ev {
                on_left_click(tray.app_handle(), Some(rect));
            }
        })
        .build(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aitl_core::{Headline, TrayView};

    fn view(h: Headline) -> TrayView {
        TrayView { headline: h, rows: vec![] }
    }

    #[test]
    fn headline_maps_to_icon_colour() {
        assert_eq!(icon_for(&Headline::NeedsYou { name: "a".into() }), TrayColour::Red);
        assert_eq!(icon_for(&Headline::YourMove { name: "a".into() }), TrayColour::Green);
        assert_eq!(icon_for(&Headline::AllWorking { count: 2 }), TrayColour::Amber);
        assert_eq!(icon_for(&Headline::AllQuiet), TrayColour::Grey);
    }

    #[test]
    fn tooltip_names_the_session() {
        assert_eq!(tooltip_for(&Headline::NeedsYou { name: "ibe-back".into() }), "Tally Light: Needs you (ibe-back)");
        assert_eq!(tooltip_for(&Headline::AllWorking { count: 2 }), "Tally Light: All working (2)");
        assert_eq!(tooltip_for(&Headline::AllQuiet), "Tally Light: All quiet");
    }

    #[test]
    fn tray_state_skips_unchanged_updates() {
        let mut st = TrayState::default();
        assert!(st.changed(&view(Headline::AllQuiet)).is_some(), "first update applies");
        assert!(st.changed(&view(Headline::AllQuiet)).is_none(), "same again: skip");
        assert!(st.changed(&view(Headline::AllWorking { count: 1 })).is_some());
    }

    #[test]
    fn stem_is_dark_on_light_bars() {
        assert_eq!(ink_for(true), Ink::Black);
        assert_eq!(ink_for(false), Ink::White);
    }

    #[test]
    fn icon_image_has_the_platform_size() {
        let img = image(TrayColour::Red, Ink::White);
        assert_eq!((img.width(), img.height()), (ICON.0, ICON.0));
        assert_eq!(img.rgba().len(), (ICON.0 * ICON.0 * 4) as usize);
    }
}
