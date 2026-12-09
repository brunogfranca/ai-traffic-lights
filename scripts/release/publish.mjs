// Publish a staged version: write its notes, add it to releases/index.json (which makes it
// live on tallylight.dev) and produce the latest.json for its GitHub release.
// CLI: node publish.mjs <version> <notesFile> <outLatestJson> [<dateISO>]
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { updaterJson, whatsNew, withRelease } from "./lib.mjs";

const SITE = "https://tallylight.dev";

const ATTEMPTS = 10;
const RETRY_MS = 1500;

/** Adds `entry` to releases/index.json, writing only over the exact index it read (its etag).
 *  Blob can return the previous index for a few seconds after an overwrite; a write based on
 *  that would drop the version just published, so a conflict means: wait, re-read, retry. */
async function addToIndex(store, entry, sleep) {
  for (let attempt = 1; attempt <= ATTEMPTS; attempt++) {
    const current = await store.readJsonVersioned("releases/index.json");
    const next = JSON.stringify(withRelease(current?.data, entry), null, 2);
    try {
      await store.put("releases/index.json", next, current ? { ifMatch: current.etag } : { overwrite: false });
      return;
    } catch (e) {
      if (!e?.conflict) throw e;
      await sleep(RETRY_MS);
    }
  }
  throw new Error(`releases/index.json kept changing; ${entry.version} was not added. Run Publish again.`);
}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function publish({ version, notesMarkdown, date, store, sleep = wait }) {
  const manifest = await store.readJson(`releases/${version}/manifest.json`);
  if (!manifest) throw new Error(`${version} is not staged: no manifest`);
  const files = new Set([manifest.files.mac, manifest.files.windows, ...Object.values(manifest.updates).map((u) => u.file)]);
  for (const f of files) if (!(await store.exists(f))) throw new Error(`${version} is not staged: ${f} is missing`);

  const entry = { ...manifest, date, notes: whatsNew(notesMarkdown) };
  await store.put(`releases/${version}/notes.md`, notesMarkdown, { overwrite: true });
  await addToIndex(store, entry, sleep);

  const githubLatestJson = updaterJson(entry, (key) => `${SITE}/updates/file/${version}/${key}`);
  return { entry, githubLatestJson };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [version, notesFile, out, date] = process.argv.slice(2);
  if (!/^\d+\.\d+\.\d+$/.test(version ?? "") || !notesFile || !out) {
    console.error("usage: node publish.mjs <X.Y.Z> <notesFile> <outLatestJson> [<dateISO>]");
    process.exit(2);
  }
  const { blobStore } = await import("./blob-store.mjs");
  const { githubLatestJson } = await publish({
    version,
    notesMarkdown: readFileSync(notesFile, "utf8"),
    date: date ?? new Date().toISOString(),
    store: blobStore(),
  });
  writeFileSync(out, JSON.stringify(githubLatestJson, null, 2));
  console.log(`Published ${version}. GitHub latest.json written to ${out}.`);
}
