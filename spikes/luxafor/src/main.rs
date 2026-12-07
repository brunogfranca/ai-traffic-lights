//! Throwaway spike: how does a Luxafor Flag respond to hidapi on this OS?
//! Usage: luxafor-spike list | color R G B | color-noprefix R G B | cycle | hold

use hidapi::{HidApi, HidDevice};
use std::{env, thread, time::Duration};

const VID: u16 = 0x04D8;
const PID: u16 = 0xF372;

fn open(api: &HidApi) -> Result<HidDevice, String> {
    api.open(VID, PID).map_err(|e| format!("open failed: {e:?}"))
}

fn write(dev: &HidDevice, rgb: [u8; 3], prefix: bool) -> Result<usize, String> {
    let cmd = [0x01, 0xFF, rgb[0], rgb[1], rgb[2], 0, 0, 0];
    let buf: Vec<u8> = if prefix { [&[0u8][..], &cmd].concat() } else { cmd.to_vec() };
    dev.write(&buf).map_err(|e| format!("write failed: {e:?}"))
}

fn rgb_args(a: &[String]) -> [u8; 3] {
    let n = |i: usize| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
    [n(2), n(3), n(4)]
}

fn main() {
    let a: Vec<String> = env::args().collect();
    let mut api = HidApi::new().expect("hidapi init");
    match a.get(1).map(String::as_str) {
        Some("list") => {
            for d in api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == PID) {
                println!("path={:?} usage_page={:#x} usage={:#x} interface={} product={:?}",
                    d.path(), d.usage_page(), d.usage(), d.interface_number(), d.product_string());
            }
        }
        Some(c @ ("color" | "color-noprefix")) => {
            let r = open(&api).and_then(|d| write(&d, rgb_args(&a), c == "color"));
            println!("{c} {:?} -> {r:?}", rgb_args(&a));
        }
        Some("cycle") => loop {
            // Reopens on every error, to observe unplug / replug recovery.
            match open(&api) {
                Err(e) => println!("{e}"),
                Ok(d) => {
                    for (name, rgb) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("yellow", [255, 180, 0]), ("off", [0, 0, 0])] {
                        let r = write(&d, rgb, true);
                        println!("{name}: {r:?}");
                        if r.is_err() { break; }
                        thread::sleep(Duration::from_secs(1));
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
            let _ = api.refresh_devices();
        },
        Some("hold") => {
            let d = open(&api);
            println!("holding: {}", d.is_ok());
            thread::sleep(Duration::from_secs(60));
        }
        _ => eprintln!("usage: luxafor-spike list | color R G B | color-noprefix R G B | cycle | hold"),
    }
}
