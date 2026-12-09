// Run: cd scripts/release && npm test
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { stage } from "./stage.mjs";

/** An in-memory stand-in for Blob. */
export function memoryStore(initial = {}) {
  const files = new Map(Object.entries(initial));
  const writes = [];
  return {
    files,
    writes,
    async put(path, data, { overwrite }) {
      if (files.has(path) && !overwrite) throw new Error(`exists: ${path}`);
      files.set(path, typeof data === "string" ? data : Buffer.from(data).toString("latin1"));
      writes.push(path);
    },
    async exists(path) {
      return files.has(path);
    },
    async readJson(path) {
      return files.has(path) ? JSON.parse(files.get(path)) : null;
    },
  };
}

function artifacts() {
  const dir = mkdtempSync(join(tmpdir(), "stage-"));
  mkdirSync(join(dir, "macos", "nested"), { recursive: true });
  mkdirSync(join(dir, "windows"));
  writeFileSync(join(dir, "macos", "Tally.Light_0.3.0_universal.dmg"), "DMG");
  writeFileSync(join(dir, "macos", "nested", "Tally.Light_universal.app.tar.gz"), "APP");
  writeFileSync(join(dir, "macos", "nested", "Tally.Light_universal.app.tar.gz.sig"), "SIG-APP");
  writeFileSync(join(dir, "windows", "Tally.Light_0.3.0_x64-setup.exe"), "EXE");
  writeFileSync(join(dir, "windows", "Tally.Light_0.3.0_x64-setup.exe.sig"), "SIG-EXE");
  writeFileSync(join(dir, "windows", "notes.txt"), "not an artifact");
  return dir;
}

test("stage uploads the five artifact files and then the manifest", async () => {
  const store = memoryStore();
  const m = await stage({ version: "0.3.0", dir: artifacts(), store });
  const p = (n) => `releases/0.3.0/${n}`;
  assert.deepEqual([...store.writes].sort(), [
    p("Tally.Light_0.3.0_universal.dmg"), p("Tally.Light_0.3.0_x64-setup.exe"), p("Tally.Light_0.3.0_x64-setup.exe.sig"),
    p("Tally.Light_universal.app.tar.gz"), p("Tally.Light_universal.app.tar.gz.sig"), p("manifest.json"),
  ].sort());
  assert.equal(store.writes.at(-1), p("manifest.json"), "manifest is written last");
  assert.equal(JSON.parse(store.files.get(p("manifest.json"))).updates["darwin-aarch64"].signature, "SIG-APP");
  assert.equal(m.files.windows, p("Tally.Light_0.3.0_x64-setup.exe"));
});

test("stage refuses a version that is already published and writes nothing", async () => {
  const store = memoryStore({ "releases/index.json": JSON.stringify({ versions: [{ version: "0.3.0" }] }) });
  await assert.rejects(stage({ version: "0.3.0", dir: artifacts(), store }), /already published/);
  assert.equal(store.writes.length, 0);
});

test("re-staging an unpublished version overwrites", async () => {
  const store = memoryStore();
  await stage({ version: "0.3.0", dir: artifacts(), store });
  await stage({ version: "0.3.0", dir: artifacts(), store });
  assert.equal(store.writes.length, 12);
});
