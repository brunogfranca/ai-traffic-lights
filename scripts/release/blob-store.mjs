// The Blob-backed store used by the stage and publish CLIs (needs BLOB_READ_WRITE_TOKEN; CI pulls it from Vercel, see vercel-env.sh).
// Shape: { put(path, data, { overwrite }), exists(path), readJson(path) } — tests use an in-memory one.
// Reads go to origin storage (useCache: false): the index is read, changed and written back
// within seconds, and a CDN copy up to a minute old would drop versions.
import * as sdk from "@vercel/blob";

/** Small files that change in place (the index) are cached for a minute, not the default month. */
const SHORT_CACHE = new Set(["releases/index.json"]);

export function blobStore(blob = sdk) {
  const read = (path) => blob.get(path, { access: "public", useCache: false });
  return {
    async put(path, data, { overwrite }) {
      await blob.put(path, data, {
        access: "public",
        addRandomSuffix: false,
        allowOverwrite: overwrite,
        ...(SHORT_CACHE.has(path) ? { cacheControlMaxAge: 60 } : {}),
      });
    },
    async exists(path) {
      try {
        await blob.head(path);
        return true;
      } catch (e) {
        if (e instanceof blob.BlobNotFoundError) return false;
        throw e;
      }
    },
    async readJson(path) {
      const result = await read(path);
      if (!result?.stream) return null;
      return JSON.parse(await new Response(result.stream).text());
    },
  };
}
