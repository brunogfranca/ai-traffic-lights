// Pure helpers for staging and publishing releases to Blob (tested by lib.test.mjs).
// Shapes (the website reads the same ones):
//   Manifest     { version, files: { mac, windows }, updates: { <UpdateKey>: { file, signature } } }
//   ReleaseEntry Manifest + { date, notes }   (notes = the "What's new" markdown)

const DARWIN_KEYS = ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"];
const WINDOWS_KEYS = ["windows-x86_64", "windows-x86_64-nsis"];

/** The Blob manifest for a version from its artifact file names and `<name>.sig` contents. */
export function manifestFrom(version, files, signatures) {
  const path = (name) => `releases/${version}/${name}`;
  const find = (test, what) => {
    const name = files.find(test);
    if (!name) throw new Error(`missing ${what}`);
    return name;
  };
  const dmg = find((n) => n.endsWith(".dmg"), "the macOS .dmg");
  const exe = find((n) => n.endsWith("-setup.exe"), "the Windows -setup.exe");
  const app = find((n) => n.endsWith(".app.tar.gz"), "the macOS .app.tar.gz");

  const updates = {};
  const add = (keys, name) => {
    const signature = signatures[`${name}.sig`];
    if (signature === undefined) throw new Error(`missing the signature for ${name}`);
    for (const k of keys) updates[k] = { file: path(name), signature };
  };
  add(DARWIN_KEYS, app);
  add(WINDOWS_KEYS, exe);
  return { version, files: { mac: path(dmg), windows: path(exe) }, updates };
}

/** Tauri's static updater format for `entry`, with each file's URL from `fileUrl(key)`. */
export function updaterJson(entry, fileUrl) {
  const platforms = {};
  for (const [key, u] of Object.entries(entry.updates)) platforms[key] = { url: fileUrl(key), signature: u.signature };
  return { version: entry.version, notes: entry.notes, pub_date: entry.date, platforms };
}

const parts = (v) => v.split(".").map(Number);
const newerFirst = (a, b) => {
  const [x, y] = [parts(a.version), parts(b.version)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return y[i] - x[i];
  return 0;
};

/** The index with `entry` added (or replacing the same version), newest first. */
export function withRelease(index, entry) {
  const others = (index?.versions ?? []).filter((e) => e.version !== entry.version);
  return { versions: [...others, entry].sort(newerFirst) };
}

/** The body of the "## What's new" section, or the whole text if there is none. */
export function whatsNew(markdown) {
  const m = markdown.match(/^##\s+What's new\s*\n([\s\S]*?)(?=^##\s|(?![\s\S]))/m);
  return (m ? m[1] : markdown).trim();
}
