//! The OS material behind our transparent windows: Liquid Glass (macOS 26+) or
//! vibrancy (older macOS), Acrylic on Windows 11 22H2+ (Mica on 21H2), nothing on
//! Windows 10 (the page is solid).

use tauri::WebviewWindow;

#[derive(Debug, PartialEq)]
pub enum Material {
    LiquidGlass,
    Vibrancy,
    Mica,
    /// See-through blur of what's behind the window (Windows 11 22H2+, drawn by DWM).
    Acrylic,
    Solid,
}

/// How a window wants its material: `radius` rounds the glass; `dark: None` follows
/// the system's light/dark mode, `Some(true)` forces dark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub radius: Option<f64>,
    pub dark: Option<bool>,
}

/// The popover: rounded glass, always dark (Signal look, like Settings and the wizard).
pub const POPOVER: Look = Look { radius: Some(18.0), dark: Some(true) };
/// Settings and the wizard: the dark "Signal" look.
pub const SIGNAL: Look = Look { radius: None, dark: Some(true) };

/// `os_style` is what `popover::os_style` reports: "mac", "win" (Windows 11) or "win10".
/// `version` is the macOS major version, or the Windows build number.
pub fn choose(os_style: &str, version: u32) -> Material {
    match os_style {
        "mac" if version >= 26 => Material::LiquidGlass,
        "mac" => Material::Vibrancy,
        // From build 22523 DWM draws Acrylic itself (smooth when dragged); before that
        // window-vibrancy falls back to an older API that lags, so 21H2 keeps Mica.
        "win" if version >= 22523 => Material::Acrylic,
        "win" => Material::Mica,
        _ => Material::Solid,
    }
}

/// Frameless windows (the popover) only get rounded corners on Windows 11 if asked;
/// without them the Acrylic glass shows square corners around the rounded page.
pub fn wants_round_corners(os_style: &str) -> bool {
    os_style == "win"
}

/// Asks Windows 11 to round `w`'s corners (the standard 8 px, which popover.css matches).
pub fn round_corners(w: &WebviewWindow) {
    if !wants_round_corners(crate::popover::os_style()) {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
        if let Ok(hwnd) = w.hwnd() {
            let pref = DWMWCP_ROUND;
            // SAFETY: a valid window handle and a pointer to a DWORD-sized value, as the API requires.
            unsafe {
                DwmSetWindowAttribute(hwnd.0 as _, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const _ as _, std::mem::size_of_val(&pref) as u32);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = w;
}

/// Puts the material behind `w`.
pub fn apply(w: &WebviewWindow, look: Look) {
    let Look { radius, dark } = look;
    #[cfg(target_os = "macos")]
    let version = crate::popover::macos_major();
    #[cfg(windows)]
    let version = crate::popover::windows_build();
    #[cfg(not(any(target_os = "macos", windows)))]
    let version = 0;
    match choose(crate::popover::os_style(), version) {
        #[cfg(windows)]
        Material::Mica => {
            let _ = window_vibrancy::apply_mica(w, dark);
        }
        // Dark comes from the window's theme (set_theme), which the callers set first.
        #[cfg(windows)]
        Material::Acrylic => {
            let _ = window_vibrancy::apply_acrylic(w, None);
        }
        #[cfg(target_os = "macos")]
        Material::LiquidGlass => {
            use window_vibrancy::{apply_liquid_glass, NSGlassEffectViewStyle};
            if apply_liquid_glass(w, NSGlassEffectViewStyle::Regular, None, radius).is_err() {
                mac_vibrancy(w, radius, dark);
            }
        }
        #[cfg(target_os = "macos")]
        Material::Vibrancy => mac_vibrancy(w, radius, dark),
        _ => {}
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (w, radius, dark);
}

#[cfg(target_os = "macos")]
fn mac_vibrancy(w: &WebviewWindow, radius: Option<f64>, dark: Option<bool>) {
    use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
    let material = if dark == Some(true) { NSVisualEffectMaterial::HudWindow } else { NSVisualEffectMaterial::Popover };
    let _ = apply_vibrancy(w, material, None, radius);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_and_signal_windows_are_dark() {
        assert_eq!(POPOVER.dark, Some(true), "the popover is dark in both OS modes since v0.1.1");
        assert_eq!(POPOVER.radius, Some(18.0));
        assert_eq!(SIGNAL.dark, Some(true));
    }

    #[test]
    fn frameless_windows_ask_windows_11_for_round_corners() {
        assert!(wants_round_corners("win"), "Windows 11 only rounds framed windows by itself");
        assert!(!wants_round_corners("win10"), "Windows 10 has no rounded corners");
        assert!(!wants_round_corners("mac"));
    }

    #[test]
    fn material_per_platform() {
        assert_eq!(choose("mac", 26), Material::LiquidGlass);
        assert_eq!(choose("mac", 15), Material::Vibrancy);
        assert_eq!(choose("win", 22000), Material::Mica, "Windows 11 21H2: Acrylic would lag when dragged");
        assert_eq!(choose("win", 22523), Material::Acrylic, "22H2+: system Acrylic, see-through");
        assert_eq!(choose("win", 26300), Material::Acrylic);
        assert_eq!(choose("win10", 0), Material::Solid);
    }
}
