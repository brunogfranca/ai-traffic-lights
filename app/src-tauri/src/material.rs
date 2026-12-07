//! The OS material behind our transparent windows: Liquid Glass (macOS 26+) or
//! vibrancy (older macOS), Mica on Windows 11, nothing on Windows 10 (the page is solid).

use tauri::WebviewWindow;

#[derive(Debug, PartialEq)]
pub enum Material {
    LiquidGlass,
    Vibrancy,
    Mica,
    Solid,
}

/// `os_style` is what `popover::os_style` reports: "mac", "win" (Windows 11) or "win10".
pub fn choose(os_style: &str, macos_major: u32) -> Material {
    match os_style {
        "mac" if macos_major >= 26 => Material::LiquidGlass,
        "mac" => Material::Vibrancy,
        "win" => Material::Mica,
        _ => Material::Solid,
    }
}

/// Puts the material behind `w`. `radius` rounds the glass (the popover); `dark`
/// forces the dark variant (Settings and the wizard use the dark "Signal" look).
pub fn apply(w: &WebviewWindow, radius: Option<f64>, dark: bool) {
    #[cfg(target_os = "macos")]
    let major = crate::popover::macos_major();
    #[cfg(not(target_os = "macos"))]
    let major = 0;
    match choose(crate::popover::os_style(), major) {
        #[cfg(windows)]
        Material::Mica => {
            let _ = window_vibrancy::apply_mica(w, Some(dark));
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
fn mac_vibrancy(w: &WebviewWindow, radius: Option<f64>, dark: bool) {
    use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
    let material = if dark { NSVisualEffectMaterial::HudWindow } else { NSVisualEffectMaterial::Popover };
    let _ = apply_vibrancy(w, material, None, radius);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_per_platform() {
        assert_eq!(choose("mac", 26), Material::LiquidGlass);
        assert_eq!(choose("mac", 15), Material::Vibrancy);
        assert_eq!(choose("win", 0), Material::Mica);
        assert_eq!(choose("win10", 0), Material::Solid);
    }
}
