import { test } from "node:test";
import assert from "node:assert/strict";
import { parseTag, stampCargo, stampJson } from "./stamp-version.mjs";

test("parseTag accetta vX.Y.Z e vX.Y.Z-N", () => {
  assert.equal(parseTag("v0.1.0"), "0.1.0");
  assert.equal(parseTag("1.2.3"), "1.2.3");
  assert.equal(parseTag("v0.2.0-1"), "0.2.0-1");
});

test("parseTag rifiuta gli altri formati", () => {
  for (const t of ["v0.1", "v0.1.0-beta", "latest", "", undefined]) {
    assert.throws(() => parseTag(t));
  }
});

test("stampJson cambia solo version", () => {
  const out = JSON.parse(stampJson('{"name":"x","version":"0.1.0","a":1}', "0.2.0"));
  assert.deepEqual(out, { name: "x", version: "0.2.0", a: 1 });
});

test("stampCargo tocca solo [workspace.package]", () => {
  const src = [
    "[workspace]",
    'members = ["a"]',
    "",
    "[workspace.package]",
    'version = "0.1.0"',
    'edition = "2024"',
    "",
    "[workspace.dependencies]",
    'serde = { version = "1" }',
    'version = "9.9.9"',
  ].join("\n");
  const out = stampCargo(src, "0.3.0");
  assert.match(out, /\[workspace\.package\]\nversion = "0\.3\.0"/);
  assert.match(out, /version = "9\.9\.9"/);
  assert.throws(() => stampCargo("[package]\nversion = \"1.0.0\"", "0.3.0"));
});
