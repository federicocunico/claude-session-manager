#!/usr/bin/env node
// Scrive una versione nei tre manifest: app/package.json, app/src-tauri/tauri.conf.json e la
// sezione [workspace.package] del Cargo.toml radice (da cui la ereditano tutti i crate).
// Il workflow di release lo esegue con il tag pushato: qualsiasi tag vX.Y.Z produce quella
// versione senza modificare i file prima.
//
//   node app/scripts/stamp-version.mjs v0.2.0      (oppure 0.2.0)
//
// Sono accettati solo X.Y.Z o X.Y.Z-N (pre-release numerica, pubblicata come pre-release).
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const VERSION_RE = /^\d+\.\d+\.\d+(-\d+)?$/;

export function parseTag(tag) {
  const v = String(tag ?? "").trim().replace(/^v/, "");
  if (!VERSION_RE.test(v)) {
    throw new Error(`Il tag "${tag}" non è vX.Y.Z o vX.Y.Z-N (es. v0.2.0 o v0.2.0-1)`);
  }
  return v;
}

export function stampJson(text, version) {
  const j = JSON.parse(text);
  j.version = version;
  return JSON.stringify(j, null, 2) + "\n";
}

/** Sostituisce `version` solo nella tabella `[workspace.package]`. */
export function stampCargo(text, version) {
  const lines = text.split("\n");
  let inTable = false;
  let done = false;
  for (let i = 0; i < lines.length; i++) {
    const t = lines[i].trim();
    if (t.startsWith("[")) inTable = t === "[workspace.package]";
    else if (inTable && !done && /^version\s*=/.test(t)) {
      lines[i] = `version = "${version}"`;
      done = true;
    }
  }
  if (!done) throw new Error("Manca version in [workspace.package] del Cargo.toml");
  return lines.join("\n");
}

function main() {
  const version = parseTag(process.argv[2]);
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  for (const f of ["app/package.json", "app/src-tauri/tauri.conf.json"]) {
    const p = join(root, f);
    writeFileSync(p, stampJson(readFileSync(p, "utf8"), version));
  }
  const cargo = join(root, "Cargo.toml");
  writeFileSync(cargo, stampCargo(readFileSync(cargo, "utf8"), version));
  console.log(`versione ${version} scritta in package.json, tauri.conf.json e Cargo.toml`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
