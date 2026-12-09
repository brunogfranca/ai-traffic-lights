// The Blob-backed store used by the stage and publish CLIs (needs BLOB_READ_WRITE_TOKEN; a GitHub Actions secret in CI).
// Shape: { put(path, data, { overwrite }), exists(path), readJson(path) } — tests use an in-memory one.
// Reads go to origin storage (useCache: false): the index is read, changed and written back
// within seconds, and a CDN copy up to a minute old would drop versions.
import * as sdk from "@vercel/blob";

/** Small files that change in place (the index) are cached for a minute, not the default month. */
const SHORT_CACHE = new Set(["releases/index.json"]);

export function blobStore(blob = sdk) {
  const read = (path) => blob.get(path, { access: "public", useCache: false });
  return {
    /** `ifMatch`: write only if the blob's etag still matches; a mismatch throws { conflict: true }. */
    async put(path, data, { overwrite = false, ifMatch } = {}) {
      try {
        await blob.put(path, data, {
          access: "public",
          addRandomSuffix: false,
          ...(ifMatch ? { ifMatch } : { allowOverwrite: overwrite }),
          ...(SHORT_CACHE.has(path) ? { cacheControlMaxAge: 60 } : {}),
        });
      } catch (e) {
        const lost = e instanceof blob.BlobPreconditionFailedError || (!overwrite && !ifMatch && /already exists/i.test(String(e?.message)));
        if (lost) throw Object.assign(new Error(`${path} changed meanwhile`), { conflict: true, cause: e });
        throw e;
      }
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
      return (await this.readJsonVersioned(path))?.data ?? null;
    },
    /** The JSON and its etag (for a later conditional put), or null if missing. */
    async readJsonVersioned(path) {
      const result = await read(path);
      if (!result?.stream) return null;
      // get() reports a weak etag (W/"…"); the conditional put compares the strong form.
      return { data: JSON.parse(await new Response(result.stream).text()), etag: result.blob.etag.replace(/^W\//, "") };
    },
  };
}
