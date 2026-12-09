// The Blob-backed store used by the stage and publish CLIs (needs BLOB_READ_WRITE_TOKEN).
// Shape: { put(path, data, { overwrite }), exists(path), readJson(path) } — tests use an in-memory one.
import { BlobNotFoundError, head, put } from "@vercel/blob";

/** Small files that change in place (the index) are cached for a minute, not the default month. */
const SHORT_CACHE = new Set(["releases/index.json"]);

export function blobStore() {
  const lookup = async (path) => {
    try {
      return await head(path);
    } catch (e) {
      if (e instanceof BlobNotFoundError) return null;
      throw e;
    }
  };
  return {
    async put(path, data, { overwrite }) {
      await put(path, data, {
        access: "public",
        addRandomSuffix: false,
        allowOverwrite: overwrite,
        ...(SHORT_CACHE.has(path) ? { cacheControlMaxAge: 60 } : {}),
      });
    },
    async exists(path) {
      return (await lookup(path)) !== null;
    },
    async readJson(path) {
      const blob = await lookup(path);
      if (!blob) return null;
      const res = await fetch(blob.url, { cache: "no-store" });
      if (!res.ok) throw new Error(`reading ${path}: HTTP ${res.status}`);
      return res.json();
    },
  };
}
