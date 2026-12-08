// Run: node app/ui/view.test.mjs
import assert from "node:assert/strict";
import { render } from "./view.js";

const MIN = 60_000;
const row = (name, status, since_ms, acknowledged = false) =>
  ({ key: { source: "Claude", id: name }, name, agent: "claude", status, since_ms, acknowledged });
const payload = (headline, rows, light_status = "NotConnected") => ({ view: { headline, rows }, light_status });

const tests = {
  renders_needs_you_hero() {
    const html = render(payload({ NeedsYou: { name: "ibe-back" } }, [row("ibe-back", "Blocked", 0)]), 4 * MIN);
    assert.match(html, /1 session needs you/);
    assert.match(html, /ibe-back is waiting for permission/);
    assert.match(html, /class="big red"/);
  },
  lists_other_sessions_with_elapsed() {
    const rows = [row("ibe-back", "Blocked", 0), row("kindred", "Done", 10 * MIN - 5_000), row("ajenda", "Working", -2 * MIN)];
    const html = render(payload({ NeedsYou: { name: "ibe-back" } }, rows), 10 * MIN);
    assert.match(html, /kindred<\/span><small>Done · just now/);
    assert.match(html, /ajenda<\/span><small>Working · 12 min/);
    assert.equal((html.match(/class="prow/g) || []).length, 2, "hero session not repeated in the list");
  },
  dims_acknowledged_waiting_rows() {
    const rows = [row("ajenda", "Working", 0), row("ibe-back", "Blocked", 0, true)];
    const html = render(payload({ AllWorking: { count: 1 } }, rows), 3 * MIN);
    assert.match(html, /class="prow dim"[^>]*>.*ibe-back<\/span><small>Waiting · 3 min/s);
  },
  escapes_session_names() {
    const evil = '<script>alert("x")</script>';
    const html = render(payload({ YourMove: { name: evil } }, [row(evil, "Done", 0)]), 0);
    assert.ok(!html.includes("<script>"), html);
    assert.match(html, /&lt;script&gt;/);
  },
  all_quiet_has_no_list() {
    const html = render(payload("AllQuiet", []), 0);
    assert.match(html, /All quiet/);
    assert.match(html, /No active sessions/);
    assert.ok(!html.includes('class="prow'));
  },
  shows_light_status() {
    assert.match(render(payload("AllQuiet", [], "Connected"), 0), /Luxafor ●/);
    assert.match(render(payload("AllQuiet", [], "AlsoControlledByLuxaforApp"), 0), /Luxafor app is also controlling your light/);
    assert.ok(!render(payload("AllQuiet", [], "NotConnected"), 0).includes("Luxafor"));
  },
};

let failed = 0;
for (const [name, fn] of Object.entries(tests)) {
  try { fn(); console.log("ok  ", name); } catch (e) { failed++; console.log("FAIL", name, "-", e.message.split("\n")[0]); }
}
console.log(failed ? `${failed} failed` : "all passed");
process.exit(failed ? 1 : 0);
