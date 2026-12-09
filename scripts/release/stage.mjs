// Stage a build: upload its installers, update packages and signatures to releases/<v>/ and
// write releases/<v>/manifest.json. Nothing is live until publish.mjs adds it to the index.
// CLI: node stage.mjs <version> <artifactsDir>
import { readdirSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";
import { manifestFrom } from "./lib.mjs";

const ARTIFACT = /(\.dmg|-setup\.exe|-setup\.exe\.sig|\.app\.tar\.gz|\.app\.tar\.gz\.sig)$/;

function artifactPaths(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((d) => d.isFile() && ARTIFACT.test(d.name))
    .map((d) => join(d.parentPath ?? d.path, d.name));
}

export async function stage({ version, dir, store }) {
  const index = await store.readJson("releases/index.json");
  if (index?.versions?.some((e) => e.version === version)) throw new Error(`${version} is already published`);

  const paths = artifactPaths(dir);
  const names = paths.map((p) => basename(p));
  const signatures = Object.fromEntries(
    paths.filter((p) => p.endsWith(".sig")).map((p) => [basename(p), readFileSync(p, "utf8").trim()]),
  );
  const manifest = manifestFrom(version, names.filter((n) => !n.endsWith(".sig")), signatures);

  for (const p of paths) await store.put(`releases/${version}/${basename(p)}`, readFileSync(p), { overwrite: true });
  await store.put(`releases/${version}/manifest.json`, JSON.stringify(manifest, null, 2), { overwrite: true });
  return manifest;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [version, dir] = process.argv.slice(2);
  if (!/^\d+\.\d+\.\d+$/.test(version ?? "") || !dir) {
    console.error("usage: node stage.mjs <X.Y.Z> <artifactsDir>");
    process.exit(2);
  }
  const { blobStore } = await import("./blob-store.mjs");
  const m = await stage({ version, dir, store: blobStore() });
  console.log(`Staged ${version}: ${Object.keys(m.updates).length} update targets. Not live until published.`);
}
