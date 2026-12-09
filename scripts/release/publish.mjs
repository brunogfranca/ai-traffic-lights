// Publish a staged version: write its notes, add it to releases/index.json (which makes it
// live on tallylight.dev) and produce the latest.json for its GitHub release.
// CLI: node publish.mjs <version> <notesFile> <outLatestJson> [<dateISO>]
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { updaterJson, whatsNew, withRelease } from "./lib.mjs";

const SITE = "https://tallylight.dev";

export async function publish({ version, notesMarkdown, date, store }) {
  const manifest = await store.readJson(`releases/${version}/manifest.json`);
  if (!manifest) throw new Error(`${version} is not staged: no manifest`);
  const files = new Set([manifest.files.mac, manifest.files.windows, ...Object.values(manifest.updates).map((u) => u.file)]);
  for (const f of files) if (!(await store.exists(f))) throw new Error(`${version} is not staged: ${f} is missing`);

  const entry = { ...manifest, date, notes: whatsNew(notesMarkdown) };
  await store.put(`releases/${version}/notes.md`, notesMarkdown, { overwrite: true });
  const index = await store.readJson("releases/index.json");
  await store.put("releases/index.json", JSON.stringify(withRelease(index, entry), null, 2), { overwrite: true });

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
