//! Tray / menu-bar icon: colour dot, tooltip and the native menu.

use crate::engine::Input;
use aitl_core::{Headline, Message, TrayView};
use std::sync::mpsc::Sender;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Rect};

/// Tray icon size in pixels (crisp at 100–200% scaling on Windows; fine in the macOS menu bar).
const ICON_PX: u32 = 32;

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
    format!("AI Traffic Lights: {what}")
}

fn rgb_of(c: TrayColour) -> [u8; 3] {
    match c {
        TrayColour::Red => [229, 50, 45],
        TrayColour::Green => [18, 161, 80],
        TrayColour::Amber => [245, 168, 0],
        TrayColour::Grey => [150, 150, 155],
    }
}

/// A filled, anti-aliased circle as RGBA pixels.
pub fn dot_rgba(c: TrayColour, size: u32) -> Vec<u8> {
    let [r, g, b] = rgb_of(c);
    let centre = (size as f32 - 1.0) / 2.0;
    let radius = size as f32 * 0.42;
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 - centre).powi(2) + (y as f32 - centre).powi(2)).sqrt();
            let alpha = (radius + 0.5 - d).clamp(0.0, 1.0); // soft 1-px edge
            px.extend_from_slice(&[r, g, b, (alpha * 255.0) as u8]);
        }
    }
    px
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
            let _ = self.icon.set_icon(Some(Image::new_owned(dot_rgba(colour, ICON_PX), ICON_PX, ICON_PX)));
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
    TrayIconBuilder::with_id("main")
        .icon(Image::new_owned(dot_rgba(TrayColour::Grey, ICON_PX), ICON_PX, ICON_PX))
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
        assert_eq!(tooltip_for(&Headline::NeedsYou { name: "ibe-back".into() }), "AI Traffic Lights: Needs you (ibe-back)");
        assert_eq!(tooltip_for(&Headline::AllWorking { count: 2 }), "AI Traffic Lights: All working (2)");
        assert_eq!(tooltip_for(&Headline::AllQuiet), "AI Traffic Lights: All quiet");
    }

    #[test]
    fn tray_state_skips_unchanged_updates() {
        let mut st = TrayState::default();
        assert!(st.changed(&view(Headline::AllQuiet)).is_some(), "first update applies");
        assert!(st.changed(&view(Headline::AllQuiet)).is_none(), "same again: skip");
        assert!(st.changed(&view(Headline::AllWorking { count: 1 })).is_some());
    }

    #[test]
    fn dot_is_round_and_coloured() {
        let px = dot_rgba(TrayColour::Red, 32);
        assert_eq!(px.len(), 32 * 32 * 4);
        let at = |x: usize, y: usize| &px[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!(at(16, 16)[3], 255, "centre is opaque");
        assert!(at(16, 16)[0] > 200 && at(16, 16)[1] < 80, "centre is red");
        assert_eq!(at(0, 0)[3], 0, "corner is transparent");
    }
}
