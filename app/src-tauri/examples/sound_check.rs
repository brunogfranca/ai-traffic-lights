//! Plays every alert sound through the default audio device, one after another.
//!
//!     cargo run -p aitl-app --example sound_check
#[allow(dead_code)]
#[path = "../src/sound.rs"]
mod sound;

use sound::Request;

fn main() {
    let tx = sound::spawn_player();
    for name in sound::ALL {
        println!("{name:?}");
        tx.send(Request { sound: name, gain: 0.7, interrupt: true }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2200));
    }
}
