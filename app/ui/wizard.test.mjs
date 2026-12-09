// Run: node app/ui/wizard.test.mjs
import assert from "node:assert/strict";
import { initialState, steps, renderStep, setChoice, finish, glow, progress } from "./wizard-steps.js";

const mac = { os: "macos", herdr_app: true, herdr_cli: false, wsl: [] };
const win = { os: "windows", herdr_app: true, herdr_cli: false,
  wsl: [{ name: "Ubuntu", running: true, python3: true }, { name: "Debian", running: true, python3: false }, { name: "Old", running: false, python3: null }] };
const settings = () => ({ version: 1, left_click: "ShowSessions", start_at_login: true, auto_update: true, wizard_done: false,
  sources: { herdr_app: false, herdr_app_machines: "All", herdr_cli: false, wsl_distros: [] },
  light: { max_pct: 100, dimmed_pct: 15, blocked: "BlinkThenDim", done: "BlinkThenDim", working: "Dim" } });

const tests = {
  mac_has_no_wsl_or_pin_steps() {
    assert.deepEqual(steps(mac, initialState(mac)), ["welcome", "herdr", "claude", "light", "done"]);
  },
  windows_with_distro_has_wsl_and_pin_steps() {
    assert.deepEqual(steps(win, initialState(win)), ["welcome", "herdr", "claude", "wsl", "light", "pin", "done"]);
    const none = setChoice(setChoice(initialState(win), "wsl:Ubuntu", false), "wsl:Debian", false);
    assert.ok(!steps(win, none).includes("wsl"), "no WSL checks without a selected distro");
  },
  herdr_step_preselects_detected() {
    const html = renderStep("herdr", initialState(win), win);
    assert.match(html, /role="switch" data-choice="herdr_app" aria-checked="true"/);
    assert.match(html, /role="switch" data-choice="herdr_cli" aria-checked="false"/);
    assert.match(html, /Claude Code hooks stay installed as a backup for sessions outside Herdr\./);
  },
  herdr_step_says_where_cli_was_found() {
    const env = { ...win, herdr_cli: true, herdr_cli_where: "WSL: Debian" };
    assert.match(renderStep("herdr", initialState(env), env), /Found in WSL: Debian/);
  },
  claude_step_lists_locations_checked_by_default() {
    const html = renderStep("claude", initialState(win), win);
    assert.match(html, /data-choice="native" aria-checked="true"/);
    assert.match(html, /data-choice="wsl:Ubuntu" aria-checked="true"/);
    assert.ok(!html.includes("wsl:Old"), "stopped distros aren't offered");
    assert.match(html, /Nothing else in your settings changes\./);
  },
  wsl_step_shows_python_fix_when_missing() {
    const html = renderStep("wsl", initialState(win), win);
    assert.match(html, /Ubuntu<\/b><span class="ok">Ready<\/span>/);
    assert.match(html, /Install Python 3 in Debian:/);
    assert.match(html, /<code>sudo apt install python3<\/code><button type="button" class="btn" data-copy="sudo apt install python3">Copy<\/button>/);
  },
  light_step_shows_connection() {
    assert.match(renderStep("light", initialState(win), win, "Connected"), /Luxafor Flag connected/);
    assert.match(renderStep("light", initialState(win), win, "NotConnected"), /No light found yet/);
    assert.match(renderStep("light", initialState(win), win, "Connected"), /id="test-light"/);
  },
  steps_have_glow() {
    assert.equal(glow("welcome"), "red");
    assert.equal(glow("wsl"), "amber");
    assert.equal(glow("light"), "amber");
    assert.equal(glow("pin"), "blue");
    assert.equal(glow("done"), "green");
    assert.equal(glow("herdr"), "none");
  },
  progress_counts_real_steps() {
    assert.deepEqual(progress(mac, initialState(mac), 0), { n: 5, label: "1 / 5", pct: 20 });
    assert.deepEqual(progress(win, initialState(win), 6), { n: 7, label: "7 / 7", pct: 100 });
  },
  welcome_and_done_show_the_logo() {
    assert.match(renderStep("welcome", initialState(win), win), /<span class="logo red hero-logo"><svg/);
    assert.match(renderStep("done", initialState(win), win), /<span class="logo green hero-logo"><svg/);
  },
  pin_step_names_the_app() {
    assert.match(renderStep("pin", initialState(win), win), /Turn on <b>Tally Light<\/b>/);
    assert.match(renderStep("pin", initialState(win), win), /drag the i from/);
    assert.match(renderStep("done", initialState(win), win), /Look for the i in your tray/);
  },
  closing_early_marks_wizard_done() {
    const out = finish(initialState(mac), settings(), false);
    assert.equal(out.settings.wizard_done, true);
    assert.equal(out.settings.sources.herdr_app, true);
  },
  closing_before_the_claude_step_installs_nothing() {
    assert.deepEqual(finish(initialState(win), settings(), false).installs, []);
    assert.deepEqual(finish(initialState(win), settings(), true).installs, ["native", "wsl:Ubuntu", "wsl:Debian"]);
  },
  finish_applies_wsl_selection_and_installs() {
    const st = setChoice(initialState(win), "wsl:Debian", false);
    const out = finish(st, settings());
    assert.deepEqual(out.settings.sources.wsl_distros, ["Ubuntu"]);
    assert.deepEqual(out.installs, ["native", "wsl:Ubuntu"]);
  },
  escapes_distro_names() {
    const env = { ...win, wsl: [{ name: "<b>x", running: true, python3: false }] };
    assert.ok(!renderStep("wsl", initialState(env), env).includes("<b>x"));
  },
};

let failed = 0;
for (const [name, fn] of Object.entries(tests)) {
  try { fn(); console.log("ok  ", name); } catch (e) { failed++; console.log("FAIL", name, "-", e.message.split("\n")[0]); }
}
console.log(failed ? `${failed} failed` : "all passed");
process.exit(failed ? 1 : 0);
