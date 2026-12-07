//! AI Traffic Lights app. Also the hook helper: `aitl hook <state> --aitl-v1`.

#[allow(dead_code)] // wired into the app in Task 6
mod engine;
mod hook_mode;
#[allow(dead_code)] // wired into the app in Task 6
mod popover;
#[allow(dead_code)] // wired into the app in Task 6
mod tray;
#[allow(dead_code)] // wired into the app in Task 6
mod light;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = hook_mode::hook_mode(&args) {
        std::process::exit(code);
    }
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("run AI Traffic Lights");
}
