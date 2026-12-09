// Run: node app/ui/settings.test.mjs
import assert from "node:assert/strict";
import { renderGeneral, renderSources, renderLight, applyChange, wavePoints, lightPreview, lightKey, focusKey } from "./settings-view.js";

const base = () => ({
  version: 1, left_click: "ShowSessions", start_at_login: true, auto_update: true, wizard_done: true,
  sources: { herdr_app: true, herdr_app_machines: "All", herdr_cli: false, wsl_distros: ["Ubuntu"] },
  light: { max_pct: 100, dimmed_pct: 15, blocked: "BlinkThenDim", done: "BlinkThenDim", working: "Dim" },
  sound: { blocked: { sound: "Pulse", volume: 80, muted: false }, done: { sound: "None", volume: 70, muted: false } },
});
const grey = lightPreview(null);

const tests = {
  general_shows_left_click_choice() {
    const html = renderGeneral(base(), "0.1.0");
    assert.match(html, /<option value="ShowSessions" selected>Show sessions<\/option>/);
    assert.match(html, /Right-click always opens the menu/);
    assert.match(html, /Version 0\.1\.0/);
    assert.match(html, />Behaviour<.*>Updates</s);
  },
  general_update_states() {
    let html = renderGeneral(base(), "0.1.0", { state: "UpToDate" });
    assert.match(html, /You&#39;re up to date|You're up to date/);
    assert.match(html, /<button type="button" class="btn" id="check-updates">Check now<\/button>/);
    html = renderGeneral(base(), "0.1.0", { state: "Available", version: "0.2.0" });
    assert.match(html, /Version 0\.2\.0 is available/);
    assert.match(html, /id="install-update"/);
    html = renderGeneral(base(), "0.1.0", { state: "Checking" });
    assert.match(html, /Checking…/);
    assert.match(html, /id="check-updates" disabled/);
    html = renderGeneral(base(), "0.1.0", { state: "Error", message: "offline" });
    assert.match(html, /Couldn&#39;t check for updates|Couldn't check for updates/);
    assert.match(html, /role="switch" data-field="auto_update" aria-checked="true"><i>/, "auto update switch enabled");
    assert.match(html, /id="release-notes">View/);
    assert.ok(!html.includes("Applies once installed"));
  },
  sources_shows_herdr_app_machines_note() {
    const html = renderSources(base(), [], []);
    assert.match(html, /All my Herdr machines/);
    assert.match(html, /This computer only/);
    assert.match(html, /Works only for sessions running in the Herdr app\./);
    assert.match(html, />Herdr<.*>Claude Code hooks</s);
  },
  sources_rows_show_status_and_buttons() {
    const rows = [
      { id: "native", label: "Windows", status: "Installed" },
      { id: "wsl:Ubuntu", label: "WSL: Ubuntu", status: "NotInstalled" },
      { id: "wsl:Debian", label: "WSL: Debian", status: "NeedsRepair" },
      { id: "wsl:Old", label: "WSL: Old", status: "NotRunning" },
      { id: "wsl:Bad", label: "WSL: Bad", status: { Error: "settings.json isn't valid JSON; fix it first" } },
    ];
    const html = renderSources(base(), rows, []);
    assert.match(html, /Windows<\/b><small><i class="sd green"><\/i>Installed<\/small>.*data-hook="native" data-action="remove">Remove/s);
    assert.match(html, /WSL: Ubuntu<\/b><small><i class="sd grey"><\/i>Not installed<\/small>.*data-action="install">Install/s);
    assert.match(html, /WSL: Debian<\/b><small><i class="sd amber"><\/i>Needs repair<\/small>.*data-action="repair">Repair/s);
    assert.match(html, /WSL: Old<\/b><small><i class="sd grey"><\/i>Not running<\/small><\/div><\/div>/, "no button for a stopped distro");
    assert.match(html, /<i class="sd red"><\/i>Error: settings\.json isn&#39;t valid JSON.*data-action="install">Retry/s);
  },
  sources_distros_strip_has_switches() {
    const html = renderSources(base(), [], [{ name: "Ubuntu", running: true }, { name: "Debian", running: false }]);
    assert.match(html, /WSL distros to watch/);
    assert.match(html, /data-field="sources\.wsl_distros:Ubuntu"[^>]*aria-checked="true"/);
    assert.match(html, /Debian<\/b><small>Not running/);
  },
  switches_are_role_switch() {
    const html = renderSources(base(), [], []);
    assert.match(html, /role="switch" data-field="sources\.herdr_app" aria-checked="true"/);
    assert.match(html, /role="switch" data-field="sources\.herdr_cli" aria-checked="false"/);
    const g = renderGeneral(base(), "0.1.0");
    assert.match(g, /role="switch" data-field="start_at_login" aria-checked="true"><i>/);
    assert.match(g, /Opens Tally Light when you sign in/);
    assert.match(g, /<h2>Tally Light<\/h2>/);
    assert.match(g, /<div class="appicon"><span class="logo red"><svg/);
  },
  light_disabled_without_device() {
    const html = renderLight(base(), "NotConnected", grey);
    assert.match(html, /No light connected\. Plug in a Luxafor to use it\./);
    assert.ok((html.match(/ disabled/g) || []).length >= 10, "controls disabled");
    assert.match(html, /class="orb grey"/);
  },
  light_modes_and_sliders_reflect_settings() {
    const s = base(); s.light.done = "BlinkThenOff"; s.light.max_pct = 60;
    const html = renderLight(s, "Connected", lightPreview({ view: { headline: { YourMove: { name: "x" } } } }));
    assert.match(html, /data-field="light\.done" data-value="BlinkThenOff" aria-pressed="true"/);
    assert.match(html, /data-field="light\.done" data-value="BlinkThenDim" aria-pressed="false"/);
    assert.match(html, /data-field="light\.max_pct" type="range" min="20" max="100" value="60"/);
    assert.match(html, /Blinks go from max brightness down to 15%, three times\./);
    assert.match(html, /showing Done/);
    const light = html.replace(/<div class="snd">.*?<\/b><\/div><\/div>/gs, ""); // sound rows have their own rules
    assert.ok(!light.includes(" disabled"), "light controls are enabled with a light");
  },
  light_also_controlled_warns() {
    const html = renderLight(base(), "AlsoControlledByLuxaforApp", grey);
    assert.match(html, /close it so the colours don&#39;t fight|close it so the colours don't fight/);
  },
  wave_points_follow_mode() {
    const ys = (m) => wavePoints(m).split(" ").map((p) => Number(p.split(",")[1]));
    assert.deepEqual([...new Set(ys("Off"))], [52]);
    const dim = ys("BlinkThenDim");
    assert.equal(dim.filter((y) => y === Math.max(...dim)).length, 3 + 2, "three drops to 15% plus the flat dim tail");
    assert.equal(ys("BlinkThenOff").at(-1), 52);
    assert.ok(ys("BlinkThenDim").at(-1) < 52);
    assert.equal(new Set(ys("Dim")).size, 1);
  },
  preview_follows_headline() {
    assert.deepEqual(lightPreview({ view: { headline: { NeedsYou: { name: "a" } } } }), { colour: "red", label: "Needs you" });
    assert.deepEqual(lightPreview({ view: { headline: { AllWorking: { count: 2 } } } }), { colour: "amber", label: "Working" });
    assert.deepEqual(lightPreview({ view: { headline: "AllQuiet" } }), { colour: "grey", label: "All quiet" });
    assert.deepEqual(lightPreview(null), { colour: "grey", label: "All quiet" });
  },
  light_key_changes_with_status_or_colour() {
    const p = lightPreview(null);
    assert.notEqual(lightKey(p, "NotConnected"), lightKey(p, "Connected"));
    assert.notEqual(lightKey(p, "Connected"), lightKey(lightPreview({ view: { headline: { YourMove: { name: "x" } } } }), "Connected"));
  },
  focus_key_finds_the_same_control_after_redraw() {
    assert.equal(focusKey({ dataset: { field: "light.done", value: "Dim" } }), '[data-field="light.done"][data-value="Dim"]');
    assert.equal(focusKey({ dataset: { field: "sources.herdr_app" } }), '[data-field="sources.herdr_app"]');
    assert.equal(focusKey({ dataset: { hook: "wsl:Ubuntu" } }), '[data-hook="wsl:Ubuntu"]');
    assert.equal(focusKey({ dataset: {} }), null);
    assert.equal(focusKey({ dataset: { field: 'a"b' } }), '[data-field="a\\"b"]');
  },
  sources_shows_loading_rows_while_checking() {
    const html = renderSources(base(), null, null);
    assert.match(html, /Herdr app/, "the rest of the pane is there at once");
    assert.match(html, /<div class="row loading" aria-busy="true">.*Checking…/s);
    assert.ok(!html.includes("WSL distros to watch"), "no distro strip until we know there are distros");
    assert.ok(!html.includes("Looking for Claude Code"));
  },
  sources_with_rows_has_no_loading_state() {
    const html = renderSources(base(), [{ id: "native", label: "Windows", status: "Installed" }], []);
    assert.ok(!html.includes("aria-busy"));
  },
  sound_rows_only_for_needs_you_and_done() {
    const html = renderLight(base(), "Connected", lightPreview(null));
    assert.match(html, /data-field="sound\.blocked\.sound"/);
    assert.match(html, /data-field="sound\.done\.sound"/);
    assert.ok(!html.includes("sound.working"), "no sound for working");
    assert.match(html, /data-field="sound\.blocked\.volume" type="range" min="0" max="100" value="80"/);
  },
  none_is_first_and_disables_the_row() {
    const html = renderLight(base(), "Connected", lightPreview(null));
    assert.match(html, /<select data-field="sound\.done\.sound"[^>]*><option value="None" selected>None<\/option><option value="Pulse">Pulse<\/option>/);
    const done = html.slice(html.indexOf('data-field="sound.done.sound"'));
    assert.match(done, /class="btn icon play" data-play="done" aria-label="Play None" disabled/);
    assert.match(done, /class="btn icon mute" data-field="sound\.done\.muted" aria-pressed="false" aria-label="Mute" disabled/);
    const blocked = html.slice(html.indexOf('data-field="sound.blocked.sound"'), html.indexOf('data-field="light.done"'));
    assert.ok(!blocked.includes(" disabled"), "a chosen sound leaves its row enabled");
  },
  sound_menu_lists_every_sound() {
    const html = renderLight(base(), "Connected", lightPreview(null));
    const menu = html.slice(html.indexOf('data-field="sound.blocked.sound"'), html.indexOf("</select>"));
    const values = [...menu.matchAll(/<option value="(\w+)"[^>]*>([^<]+)</g)].map((m) => `${m[1]}:${m[2]}`);
    assert.deepEqual(values, ["None:None", "Pulse:Pulse", "Knock:Knock", "Bell:Bell", "Chime:Chime", "Ping:Ping",
      "Blocked:Blocked", "Ding:Ding", "SoftChime:Soft chime"]);
  },
  sound_controls_have_names() {
    const html = renderLight(base(), "Connected", lightPreview(null));
    assert.match(html, /<select data-field="sound\.blocked\.sound" aria-label="Needs you sound">/);
    assert.match(html, /data-field="sound\.done\.volume" type="range"[^>]*aria-label="Done volume"/);
  },
  mute_reflects_and_dims() {
    const s = base(); s.sound.blocked.muted = true;
    const html = renderLight(s, "Connected", lightPreview(null));
    assert.match(html, /class="btn icon mute" data-field="sound\.blocked\.muted" aria-pressed="true" aria-label="Unmute"/);
    assert.match(html, /<div class="sndrow off">/);
  },
  sound_controls_work_without_a_light() {
    const html = renderLight(base(), "NotConnected", lightPreview(null));
    const blocked = html.slice(html.indexOf('data-field="sound.blocked.sound"'), html.indexOf('data-field="light.done"'));
    assert.ok(!blocked.includes(" disabled"), "sound doesn't need the Luxafor");
  },
  escapes_distro_names() {
    const html = renderSources(base(), [{ id: "wsl:<b>x", label: "WSL: <b>x", status: "NotInstalled" }], [{ name: "<b>x", running: true }]);
    assert.ok(!html.includes("<b>x"), html);
  },
  apply_change_updates_nested_fields() {
    let s = applyChange(base(), "light.max_pct", "60");
    assert.equal(s.light.max_pct, 60);
    s = applyChange(s, "sources.herdr_app", false);
    assert.equal(s.sources.herdr_app, false);
    s = applyChange(s, "left_click", "DismissAll");
    assert.equal(s.left_click, "DismissAll");
    s = applyChange(s, "sources.wsl_distros:Debian", true);
    assert.deepEqual(s.sources.wsl_distros, ["Ubuntu", "Debian"]);
    s = applyChange(s, "sources.wsl_distros:Ubuntu", false);
    assert.deepEqual(s.sources.wsl_distros, ["Debian"]);
    assert.equal(base().light.max_pct, 100, "input not mutated");
  },
};

let failed = 0;
for (const [name, fn] of Object.entries(tests)) {
  try { fn(); console.log("ok  ", name); } catch (e) { failed++; console.log("FAIL", name, "-", e.message.split("\n")[0]); }
}
console.log(failed ? `${failed} failed` : "all passed");
process.exit(failed ? 1 : 0);
