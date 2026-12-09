// Run: cd scripts/release && npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { publish } from "./publish.mjs";
import { memoryStore } from "./memory-store.mjs";

const NOTES = "## What's new\n\n- **Faster.** It is.\n\n## Install\n\n- Download it.";
const manifest = {
  version: "0.3.0",
  files: { mac: "releases/0.3.0/a.dmg", windows: "releases/0.3.0/a-setup.exe" },
  updates: { "darwin-aarch64": { file: "releases/0.3.0/a.app.tar.gz", signature: "S2" }, "windows-x86_64": { file: "releases/0.3.0/a-setup.exe", signature: "S1" } },
};
const staged = (extra = {}) =>
  memoryStore({
    "releases/0.3.0/manifest.json": JSON.stringify(manifest),
    "releases/0.3.0/a.dmg": "x",
    "releases/0.3.0/a-setup.exe": "x",
    "releases/0.3.0/a.app.tar.gz": "x",
    "releases/index.json": JSON.stringify({ versions: [{ version: "0.2.0" }] }),
    ...extra,
  });

test("publish writes the notes, then the index, newest first, with the What's new text", async () => {
  const store = staged();
  const { entry, githubLatestJson } = await publish({ version: "0.3.0", notesMarkdown: NOTES, date: "2026-12-10T00:00:00Z", store });
  assert.deepEqual(store.writes, ["releases/0.3.0/notes.md", "releases/index.json"]);
  assert.equal(store.files.get("releases/0.3.0/notes.md"), NOTES);
  const index = JSON.parse(store.files.get("releases/index.json"));
  assert.deepEqual(index.versions.map((v) => v.version), ["0.3.0", "0.2.0"]);
  assert.equal(entry.notes, "- **Faster.** It is.");
  assert.equal(entry.date, "2026-12-10T00:00:00Z");
  assert.equal(githubLatestJson.platforms["darwin-aarch64"].url, "https://tallylight.dev/updates/file/0.3.0/darwin-aarch64");
});

test("publish refuses when a staged file is missing, and leaves the index alone", async () => {
  const store = staged();
  store.files.delete("releases/0.3.0/a.app.tar.gz");
  const before = store.files.get("releases/index.json");
  await assert.rejects(publish({ version: "0.3.0", notesMarkdown: NOTES, date: "d", store }), /not staged/);
  assert.equal(store.files.get("releases/index.json"), before);
  assert.equal(store.writes.length, 0);
});

test("publish refuses a version with no manifest", async () => {
  await assert.rejects(publish({ version: "0.4.0", notesMarkdown: NOTES, date: "d", store: staged() }), /not staged/);
});
