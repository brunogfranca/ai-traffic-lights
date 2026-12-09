// Run: cd scripts/release && npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { pickArtifacts } from "./collect.mjs";

test("pickArtifacts keeps installers, update packages and signatures from tauri-action's paths", () => {
  const paths = JSON.stringify([
    "D:\\a\\repo\\target\\release\\bundle\\nsis\\Tally Light_0.3.0_x64-setup.exe",
    "D:\\a\\repo\\target\\release\\bundle\\nsis\\Tally Light_0.3.0_x64-setup.exe.sig",
    "/Users/runner/work/target/universal-apple-darwin/release/bundle/macos/Tally Light.app",
    "/Users/runner/work/target/universal-apple-darwin/release/bundle/macos/Tally Light.app.tar.gz",
    "/Users/runner/work/target/universal-apple-darwin/release/bundle/macos/Tally Light.app.tar.gz.sig",
    "/Users/runner/work/target/universal-apple-darwin/release/bundle/dmg/Tally Light_0.3.0_universal.dmg",
  ]);
  assert.deepEqual(pickArtifacts(paths).map((p) => p.split(/[\\/]/).pop()), [
    "Tally Light_0.3.0_x64-setup.exe",
    "Tally Light_0.3.0_x64-setup.exe.sig",
    "Tally Light.app.tar.gz",
    "Tally Light.app.tar.gz.sig",
    "Tally Light_0.3.0_universal.dmg",
  ]);
});

test("pickArtifacts ignores CRLF line endings and stray whitespace", () => {
  assert.equal(pickArtifacts('["C:\\\\x\\\\a-setup.exe\\r"]\r\n').length, 1);
});
