// Run: cd scripts/release && npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { manifestFrom, updaterJson, withRelease, whatsNew } from "./lib.mjs";

const FILES = ["Tally.Light_0.3.0_universal.dmg", "Tally.Light_0.3.0_x64-setup.exe", "Tally.Light_universal.app.tar.gz"];
const SIGS = { "Tally.Light_0.3.0_x64-setup.exe.sig": "S1", "Tally.Light_universal.app.tar.gz.sig": "S2" };
const KEYS = ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app", "windows-x86_64", "windows-x86_64-nsis"];

test("manifest picks the installers and maps every update key to its file and signature", () => {
  const m = manifestFrom("0.3.0", FILES, SIGS);
  assert.equal(m.version, "0.3.0");
  assert.equal(m.files.mac, "releases/0.3.0/Tally.Light_0.3.0_universal.dmg");
  assert.equal(m.files.windows, "releases/0.3.0/Tally.Light_0.3.0_x64-setup.exe");
  assert.deepEqual(Object.keys(m.updates).sort(), [...KEYS].sort());
  assert.equal(m.updates["windows-x86_64-nsis"].signature, "S1");
  assert.equal(m.updates["darwin-x86_64-app"].file, "releases/0.3.0/Tally.Light_universal.app.tar.gz");
  assert.equal(m.updates["darwin-aarch64"].signature, "S2");
});

test("manifest refuses when a signature is missing", () => {
  assert.throws(() => manifestFrom("0.3.0", FILES, { "Tally.Light_0.3.0_x64-setup.exe.sig": "S1" }), /missing/);
});

test("manifest refuses when an installer is missing", () => {
  assert.throws(() => manifestFrom("0.3.0", FILES.slice(1), SIGS), /missing/);
});

test("updater JSON has all six platforms with the given URLs", () => {
  const entry = { ...manifestFrom("0.3.0", FILES, SIGS), date: "2026-12-10T00:00:00Z", notes: "- A" };
  const j = updaterJson(entry, (k) => "https://tallylight.dev/updates/file/0.3.0/" + k);
  assert.equal(j.version, "0.3.0");
  assert.equal(j.notes, "- A");
  assert.equal(j.pub_date, "2026-12-10T00:00:00Z");
  assert.deepEqual(Object.keys(j.platforms).sort(), [...KEYS].sort());
  assert.ok(j.platforms["darwin-aarch64"].url.endsWith("/darwin-aarch64"));
  assert.equal(j.platforms["windows-x86_64"].signature, "S1");
});

test("index stays newest first by numeric version, and re-adding replaces", () => {
  const e = (v) => ({ version: v });
  let idx = { versions: [] };
  for (const v of ["0.2.0", "0.10.0", "0.9.1"]) idx = withRelease(idx, e(v));
  assert.deepEqual(idx.versions.map((x) => x.version), ["0.10.0", "0.9.1", "0.2.0"]);
  idx = withRelease(idx, { version: "0.9.1", date: "again" });
  assert.equal(idx.versions.length, 3);
  assert.equal(idx.versions[1].date, "again");
});

test("whatsNew keeps only the What's new section", () => {
  assert.equal(whatsNew("## What's new\n\n- A\n\n## Install\n\n- B"), "- A");
  assert.equal(whatsNew("Just text"), "Just text");
});
