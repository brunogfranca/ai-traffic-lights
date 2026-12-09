// Run: cd scripts/release && npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { blobStore } from "./blob-store.mjs";

const streamOf = (text) => new Response(text).body;

test("readJson reads from origin storage, not the CDN cache", async () => {
  const calls = [];
  const store = blobStore({
    get: async (path, opts) => {
      calls.push([path, opts]);
      return { statusCode: 200, stream: streamOf('{"versions":[]}') };
    },
  });
  assert.deepEqual(await store.readJson("releases/index.json"), { versions: [] });
  assert.equal(calls[0][0], "releases/index.json");
  assert.equal(calls[0][1].useCache, false);
});

test("readJson is null for a missing blob", async () => {
  const store = blobStore({ get: async () => null });
  assert.equal(await store.readJson("releases/0.9.9/manifest.json"), null);
});

test("exists asks for metadata only and is false for a missing blob", async () => {
  class BlobNotFoundError extends Error {}
  const store = blobStore({
    BlobNotFoundError,
    get: async () => { throw new Error("must not download"); },
    head: async (path) => { if (path.endsWith("missing.dmg")) throw new BlobNotFoundError(); return { size: 1 }; },
  });
  assert.equal(await store.exists("releases/0.3.0/a.dmg"), true);
  assert.equal(await store.exists("releases/0.3.0/missing.dmg"), false);
});
