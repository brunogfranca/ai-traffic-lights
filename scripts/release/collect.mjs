// Copy the files a release needs out of tauri-action's build output, on macOS and Windows alike.
// CLI: PATHS='<tauri-action artifactPaths JSON>' node collect.mjs <outDir>
import { copyFileSync, mkdirSync } from "node:fs";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";

const WANTED = /(\.dmg|-setup\.exe|-setup\.exe\.sig|\.app\.tar\.gz|\.app\.tar\.gz\.sig)$/;

/** The artifact paths worth releasing, from the JSON array tauri-action outputs. */
export function pickArtifacts(json) {
  return JSON.parse(json.trim())
    .map((p) => String(p).trim())
    .filter((p) => WANTED.test(p));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const out = process.argv[2];
  if (!out || !process.env.PATHS) {
    console.error("usage: PATHS='<json>' node collect.mjs <outDir>");
    process.exit(2);
  }
  mkdirSync(out, { recursive: true });
  const files = pickArtifacts(process.env.PATHS);
  if (files.length === 0) {
    console.error("No installers found in tauri-action's output");
    process.exit(1);
  }
  for (const f of files) {
    copyFileSync(f, join(out, basename(f.replaceAll("\\", "/"))));
    console.log(`collected ${basename(f.replaceAll("\\", "/"))}`);
  }
}
