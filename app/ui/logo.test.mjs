// Run: node app/ui/logo.test.mjs
import assert from "node:assert/strict";
import { logo } from "./logo.js";

const tests = {
  lit_states_glow_in_their_colour() {
    for (const [c, hex] of [["red", "#ff453a"], ["green", "#30d158"], ["amber", "#ffb340"]]) {
      const html = logo(c);
      assert.match(html, new RegExp(`^<span class="logo ${c}"><svg`));
      assert.ok(html.includes(`stop-color="${hex}"`), `${c} halo uses ${hex}`);
      assert.match(html, /<radialGradient id="tl-halo-/);
    }
  },
  gradient_ids_differ_per_colour() {
    const ids = (h) => [...h.matchAll(/id="([^"]+)"/g)].map((m) => m[1]);
    const red = ids(logo("red")), green = ids(logo("green"));
    assert.equal(red.filter((i) => green.includes(i)).length, 0, "two logos on one page don't share gradient ids");
  },
  off_and_grey_are_the_plain_i() {
    for (const c of ["off", "grey"]) {
      const html = logo(c);
      assert.match(html, /^<span class="logo off"><svg/);
      assert.ok(!html.includes("Gradient"), "no glow when nothing is lit");
    }
  },
  extra_class_is_added() {
    assert.match(logo("green", "hero-logo"), /^<span class="logo green hero-logo">/);
  },
  is_decorative() {
    assert.match(logo("red"), /<svg[^>]*aria-hidden="true"/);
  },
};

let failed = 0;
for (const [name, fn] of Object.entries(tests)) {
  try { fn(); console.log("ok  ", name); } catch (e) { failed++; console.log("FAIL", name, "-", e.message.split("\n")[0]); }
}
console.log(failed ? `${failed} failed` : "all passed");
process.exit(failed ? 1 : 0);
