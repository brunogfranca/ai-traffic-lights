// Test helper: an in-memory stand-in for the Blob store.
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

