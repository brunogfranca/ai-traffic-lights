// Test helper: an in-memory stand-in for the Blob store. Every write gets a new etag.
// `staleReads`: after each write, that many readJsonVersioned calls still return the
// previous content and etag, as Blob did for a few seconds after an overwrite.
export function memoryStore(initial = {}, { staleReads = 0 } = {}) {
  const files = new Map(Object.entries(initial));
  const etags = new Map([...files.keys()].map((k) => [k, "e0"]));
  const previous = new Map();
  const staleLeft = new Map();
  const writes = [];
  let n = 0;
  return {
    files,
    writes,
    async put(path, data, { overwrite, ifMatch } = {}) {
      if (ifMatch !== undefined && etags.get(path) !== ifMatch) throw Object.assign(new Error("conflict"), { conflict: true });
      if (ifMatch === undefined && files.has(path) && !overwrite) throw Object.assign(new Error(`exists: ${path}`), { conflict: true });
      previous.set(path, { text: files.get(path), etag: etags.get(path) });
      files.set(path, typeof data === "string" ? data : Buffer.from(data).toString("latin1"));
      etags.set(path, `e${++n}`);
      staleLeft.set(path, staleReads);
      writes.push(path);
    },
    async exists(path) {
      return files.has(path);
    },
    async readJson(path) {
      return (await this.readJsonVersioned(path))?.data ?? null;
    },
    async readJsonVersioned(path) {
      if ((staleLeft.get(path) ?? 0) > 0) {
        staleLeft.set(path, staleLeft.get(path) - 1);
        const p = previous.get(path);
        return p?.text === undefined ? null : { data: JSON.parse(p.text), etag: p.etag };
      }
      return files.has(path) ? { data: JSON.parse(files.get(path)), etag: etags.get(path) } : null;
    },
  };
}
