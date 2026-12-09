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
      return { statusCode: 200, stream: streamOf('{"versions":[]}'), blob: { etag: '"abc"' } };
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

test("readJsonVersioned returns the data with its etag", async () => {
  const store = blobStore({ get: async () => ({ statusCode: 200, stream: streamOf('{"a":1}'), blob: { etag: '"e1"' } }) });
  assert.deepEqual(await store.readJsonVersioned("x.json"), { data: { a: 1 }, etag: '"e1"' });
});

test("a conditional put that loses the race is reported as a conflict", async () => {
  class BlobPreconditionFailedError extends Error {}
  const calls = [];
  const store = blobStore({
    BlobPreconditionFailedError,
    put: async (path, data, opts) => { calls.push(opts); throw new BlobPreconditionFailedError("etag mismatch"); },
  });
  await assert.rejects(store.put("releases/index.json", "{}", { ifMatch: '"e1"' }), (e) => e.conflict === true);
  assert.equal(calls[0].ifMatch, '"e1"');
  assert.equal(calls[0].allowOverwrite, undefined, "ifMatch and allowOverwrite are never combined");
});

test("readJsonVersioned turns get()'s weak etag into the strong one put({ ifMatch }) compares", async () => {
  const store = blobStore({ get: async () => ({ statusCode: 200, stream: streamOf("{}"), blob: { etag: 'W/"b1e724ed"' } }) });
  assert.equal((await store.readJsonVersioned("releases/index.json")).etag, '"b1e724ed"');
});
