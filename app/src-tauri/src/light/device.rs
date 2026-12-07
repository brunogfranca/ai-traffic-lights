//! Real HID access through hidapi, the Luxafor-app check, and the light thread.

use super::luxafor::{HidDevice, HidOpener, LightStatus, Luxafor};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VID: u16 = 0x04D8;
const PID: u16 = 0xF372;

struct Hid(hidapi::HidDevice);

impl HidDevice for Hid {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf).map_err(|e| std::io::Error::other(e.to_string()))
    }
}

/// Opens the first Luxafor Flag by USB ids, rescanning devices each time.
pub struct HidApiOpener {
    api: Option<hidapi::HidApi>,
}

impl HidApiOpener {
    pub fn new() -> Self {
        HidApiOpener { api: hidapi::HidApi::new().ok() }
    }
}

impl HidOpener for HidApiOpener {
    fn open(&mut self) -> std::io::Result<Box<dyn HidDevice>> {
        let api = match self.api.as_mut() {
            Some(a) => a,
            None => {
                self.api = hidapi::HidApi::new().ok();
                self.api.as_mut().ok_or_else(|| std::io::Error::other("hidapi unavailable"))?
            }
        };
        let _ = api.refresh_devices(); // picks up a replugged light
        let dev = api.open(VID, PID).map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Box::new(Hid(dev)))
    }
}

/// True if the Luxafor desktop app runs (it would fight over the colour).
pub fn luxafor_app_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq LuxaforApp.exe", "/NH"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("LuxaforApp"))
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("pgrep").args(["-i", "luxafor"]).output().map(|o| o.status.success()).unwrap_or(false)
    }
}

/// What the light thread is asked to do.
pub enum LightCommand {
    /// Show this colour (None = off).
    Set(Option<[u8; 3]>),
    /// Play the test sequence, then return to the current colour.
    Test,
}

/// Owns the light on its own thread: applies the newest requested colour and
/// polls for reconnects every 200 ms. `status` is updated for the popover.
pub fn spawn_light_thread(rx: Receiver<LightCommand>, status: Arc<Mutex<LightStatus>>) {
    std::thread::spawn(move || {
        let mut lux = Luxafor::new(HidApiOpener::new(), Box::new(Instant::now), Box::new(luxafor_app_running));
        loop {
            lux.poll();
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(LightCommand::Test) => lux.play_test(std::thread::sleep),
                Ok(LightCommand::Set(mut rgb)) => {
                    // Only the newest colour matters if several queued up.
                    let mut test = false;
                    while let Ok(newer) = rx.try_recv() {
                        match newer {
                            LightCommand::Set(c) => rgb = c,
                            LightCommand::Test => test = true,
                        }
                    }
                    lux.set(rgb);
                    if test {
                        lux.play_test(std::thread::sleep);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if let Ok(mut s) = status.lock() {
                *s = lux.status();
            }
        }
    });
}
