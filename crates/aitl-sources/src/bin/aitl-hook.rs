//! `aitl-hook <state> [--aitl-v1] [--endpoint <path-or-pipe>]`
//! Run by Claude Code hooks. Always exits 0 and prints nothing, so a missing
//! or broken app never affects the agent.

use aitl_sources::hook::{build_line, default_endpoint, send, Endpoint};
use aitl_sources::wire::{encode, HookState};
use std::io::Read;
use std::time::Duration;

fn main() {
    // Any panic is swallowed: the agent must never see an error from us.
    let _ = std::panic::catch_unwind(run);
    std::process::exit(0);
}

fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(state) = args.first().and_then(|s| s.parse::<HookState>().ok()) else { return };
    let endpoint = match args.iter().position(|a| a == "--endpoint").and_then(|i| args.get(i + 1)) {
        Some(e) if e.contains('/') || e.contains('\\') => Endpoint::UnixPath(e.into()),
        Some(e) => Endpoint::WindowsPipe(e.clone()),
        None => default_endpoint(),
    };
    let mut stdin = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin);
    let pane = std::env::var("HERDR_PANE_ID").ok().filter(|p| !p.is_empty());
    let hc = std::env::var("HC_TERMINAL_ID").ok().filter(|t| !t.is_empty());
    let line = build_line(state, &stdin, pane, hc);
    send(&endpoint, &encode(&line), Duration::from_millis(300));
}
