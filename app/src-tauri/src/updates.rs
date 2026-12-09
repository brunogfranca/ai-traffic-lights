//! In-app updates: what to do after a check, and when it's safe to restart.
//! The plugin calls live in `run_*`; the decisions are pure functions (tested).

use aitl_core::Headline;
use serde::Serialize;

/// What the Settings window shows. Serialised as `{"state": "...", ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state")]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available { version: String },
    Downloading { pct: u8 },
    Ready { version: String },
    Error { message: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Show(UpdateStatus),
    DownloadAndInstall(String),
}

/// What follows a check: with automatic updates on, a found update is fetched and
/// installed; otherwise it's only shown.
pub fn after_check(found: Option<String>, auto: bool) -> Next {
    match found {
        Some(v) if auto => Next::DownloadAndInstall(v),
        Some(version) => Next::Show(UpdateStatus::Available { version }),
        None => Next::Show(UpdateStatus::UpToDate),
    }
}

/// Restarting (to finish an update) is only polite when nothing needs the user
/// and nothing is mid-work.
pub fn may_restart(h: &Headline) -> bool {
    matches!(h, Headline::AllQuiet)
}

/// A new check would throw away work in progress (or a downloaded update).
pub fn should_check(st: &UpdateStatus) -> bool {
    !matches!(st, UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Ready { .. })
}

/// Install a downloaded update now? Only with automatic updates still on, and quiet.
pub fn auto_install_now(st: &UpdateStatus, auto: bool, h: &Headline) -> bool {
    matches!(st, UpdateStatus::Ready { .. }) && auto && may_restart(h)
}

// ---------- runtime (plugin calls; checked by the owner, Plan 5 Task 7) ----------

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Shared update state (managed by Tauri).
pub struct Updates {
    status: Mutex<UpdateStatus>,
    /// The update found by the last check, and its downloaded installer once fetched.
    pending: Mutex<Option<(Update, Option<Vec<u8>>)>>,
    /// One check, download or install at a time (a double click must not install twice).
    busy: AtomicBool,
    /// Mirrors the "Install updates automatically" setting.
    pub auto: Arc<AtomicBool>,
}

impl Updates {
    pub fn new(auto: bool) -> Self {
        Updates { status: Mutex::new(UpdateStatus::Idle), pending: Mutex::new(None), busy: AtomicBool::new(false), auto: Arc::new(AtomicBool::new(auto)) }
    }
}

fn set(app: &AppHandle, st: UpdateStatus) {
    if let Ok(mut s) = app.state::<Updates>().status.lock() {
        if *s == st {
            return; // e.g. the same download % again: no redraw
        }
        *s = st.clone();
    }
    let _ = app.emit_to("settings", "update-status", st);
}

fn status(app: &AppHandle) -> UpdateStatus {
    app.state::<Updates>().status.lock().map(|s| s.clone()).unwrap_or(UpdateStatus::Idle)
}

/// Runs `f` unless another check/download/install is running.
async fn exclusive<F: std::future::Future<Output = ()>>(app: &AppHandle, f: F) {
    let u = app.state::<Updates>();
    if u.busy.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    f.await;
    u.busy.store(false, Ordering::SeqCst);
}

/// The popover's last headline, if the engine has drawn one.
fn headline(app: &AppHandle) -> Option<Headline> {
    let last = app.state::<crate::popover::PopoverState>().last.lock().ok()?.clone()?;
    serde_json::from_value(last.get("view")?.get("headline")?.clone()).ok()
}

/// Checks GitHub; `auto` decides between showing and installing.
async fn check(app: &AppHandle, auto: bool) {
    if !should_check(&status(app)) {
        return;
    }
    set(app, UpdateStatus::Checking);
    let found = match app.updater() {
        Ok(u) => u.check().await,
        Err(e) => Err(e),
    };
    match found {
        Err(e) => set(app, UpdateStatus::Error { message: e.to_string() }),
        Ok(update) => {
            let version = update.as_ref().map(|u| u.version.clone());
            if let Ok(mut p) = app.state::<Updates>().pending.lock() {
                *p = update.map(|u| (u, None));
            }
            match after_check(version, auto) {
                Next::Show(st) => set(app, st),
                Next::DownloadAndInstall(v) => {
                    if download(app).await {
                        set(app, UpdateStatus::Ready { version: v });
                    }
                }
            }
        }
    }
}

/// Fetches the pending update's installer (kept until it's safe to install).
async fn download(app: &AppHandle) -> bool {
    let Some(update) = app.state::<Updates>().pending.lock().ok().and_then(|p| p.as_ref().map(|(u, _)| u.clone())) else {
        return false;
    };
    let a = app.clone();
    let mut got = 0usize;
    let bytes = update
        .download(
            move |chunk, total| {
                got += chunk;
                let pct = total.map(|t| (got as u64 * 100 / t.max(1)) as u8).unwrap_or(0);
                set(&a, UpdateStatus::Downloading { pct: pct.min(100) });
            },
            || {},
        )
        .await;
    match bytes {
        Ok(b) => {
            if let Ok(mut p) = app.state::<Updates>().pending.lock() {
                *p = Some((update, Some(b)));
            }
            true
        }
        Err(e) => {
            set(app, UpdateStatus::Error { message: e.to_string() });
            false
        }
    }
}

/// Installs the downloaded update and restarts. On Windows `install` runs the
/// installer and exits this process itself, so `restart` is only reached on macOS.
fn install_and_restart(app: &AppHandle) {
    let pending = app.state::<Updates>().pending.lock().ok().and_then(|mut p| p.take());
    if let Some((update, Some(bytes))) = pending {
        match update.install(bytes) {
            Ok(()) => app.restart(),
            Err(e) => set(app, UpdateStatus::Error { message: e.to_string() }),
        }
    }
}

/// Background loop: first check 30 s after start, then every 6 h; a downloaded
/// update is installed at the first quiet moment (checked every minute).
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        let mut since_check = Duration::from_secs(6 * 3600);
        loop {
            let auto = app.state::<Updates>().auto.load(Ordering::SeqCst);
            if since_check >= Duration::from_secs(6 * 3600) {
                tauri::async_runtime::block_on(exclusive(&app, check(&app, auto)));
                since_check = Duration::ZERO;
            }
            if headline(&app).is_some_and(|h| auto_install_now(&status(&app), auto, &h)) {
                tauri::async_runtime::block_on(exclusive(&app, async { install_and_restart(&app) }));
            }
            std::thread::sleep(Duration::from_secs(60));
            since_check += Duration::from_secs(60);
        }
    });
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> UpdateStatus {
    app.state::<Updates>().status.lock().map(|s| s.clone()).unwrap_or(UpdateStatus::Idle)
}

/// "Check now": always just shows the result.
#[tauri::command]
pub async fn check_updates(app: AppHandle) {
    exclusive(&app, check(&app, false)).await;
}

/// "Install and restart" / "Restart now": the person asked, so do it now.
#[tauri::command]
pub async fn install_update(app: AppHandle) {
    let a = app.clone();
    exclusive(&app, async move {
        let downloaded = a.state::<Updates>().pending.lock().ok().is_some_and(|p| matches!(p.as_ref(), Some((_, Some(_)))));
        if downloaded || download(&a).await {
            install_and_restart(&a);
        }
    })
    .await;
}

/// The website's changelog entry for `version` (the "What's new" link in Settings).
pub fn release_notes_url(version: &str) -> String {
    format!("https://tallylight.dev/changelog#v{version}")
}

#[tauri::command]
pub fn open_release_notes(app: AppHandle) {
    use tauri_plugin_opener::OpenerExt;
    let url = release_notes_url(&app.package_info().version.to_string());
    let _ = app.opener().open_url(url, None::<&str>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_open_the_website_changelog() {
        assert_eq!(release_notes_url("0.3.0"), "https://tallylight.dev/changelog#v0.3.0");
    }

    #[test]
    fn may_restart_only_when_all_quiet() {
        assert!(may_restart(&Headline::AllQuiet));
        assert!(!may_restart(&Headline::NeedsYou { name: "a".into() }));
        assert!(!may_restart(&Headline::YourMove { name: "a".into() }));
        assert!(!may_restart(&Headline::AllWorking { count: 1 }));
    }

    #[test]
    fn after_check_auto_installs_only_when_on() {
        assert_eq!(after_check(Some("0.2.0".into()), true), Next::DownloadAndInstall("0.2.0".into()));
        assert_eq!(after_check(Some("0.2.0".into()), false), Next::Show(UpdateStatus::Available { version: "0.2.0".into() }));
        assert_eq!(after_check(None, true), Next::Show(UpdateStatus::UpToDate));
        assert_eq!(after_check(None, false), Next::Show(UpdateStatus::UpToDate));
    }

    #[test]
    fn a_ready_or_busy_update_is_not_checked_again() {
        assert!(should_check(&UpdateStatus::Idle));
        assert!(should_check(&UpdateStatus::UpToDate));
        assert!(should_check(&UpdateStatus::Error { message: "x".into() }));
        assert!(should_check(&UpdateStatus::Available { version: "1".into() }));
        assert!(!should_check(&UpdateStatus::Checking));
        assert!(!should_check(&UpdateStatus::Downloading { pct: 3 }));
        assert!(!should_check(&UpdateStatus::Ready { version: "1".into() }), "keeps the download");
    }

    #[test]
    fn quiet_install_respects_the_setting() {
        let ready = UpdateStatus::Ready { version: "1".into() };
        assert!(auto_install_now(&ready, true, &Headline::AllQuiet));
        assert!(!auto_install_now(&ready, false, &Headline::AllQuiet), "turned off after downloading");
        assert!(!auto_install_now(&ready, true, &Headline::AllWorking { count: 1 }));
        assert!(!auto_install_now(&UpdateStatus::UpToDate, true, &Headline::AllQuiet));
    }

    #[test]
    fn check_error_is_reported_not_fatal() {
        let v = serde_json::to_value(UpdateStatus::Error { message: "offline".into() }).unwrap();
        assert_eq!(v, serde_json::json!({ "state": "Error", "message": "offline" }));
        let v = serde_json::to_value(UpdateStatus::Available { version: "0.2.0".into() }).unwrap();
        assert_eq!(v, serde_json::json!({ "state": "Available", "version": "0.2.0" }));
    }
}
