//! Owner check: `cargo run -p aitl-app --example light_check`
//! Cycles red, green, yellow, off for 40 s; unplug and replug the Flag midway.
#[allow(dead_code)] // the example uses only part of the module
#[path = "../src/light/mod.rs"]
mod light;

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

fn main() {
    let (tx, rx) = mpsc::channel();
    let status = Arc::new(Mutex::new(light::luxafor::LightStatus::NotConnected));
    light::device::spawn_light_thread(rx, status.clone());
    let colours = [("red", Some([255, 0, 0])), ("green", Some([0, 255, 0])), ("yellow", Some([255, 180, 0])), ("off", None)];
    for i in 0..40 {
        let (name, rgb) = colours[i % colours.len()];
        tx.send(light::device::LightCommand::Set(rgb)).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        println!("{name:6} status: {:?}", *status.lock().unwrap());
    }
    tx.send(light::device::LightCommand::Set(None)).unwrap();
    std::thread::sleep(Duration::from_millis(500));
}
