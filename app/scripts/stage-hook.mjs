// Builds csm-hook in release mode and copies it where Tauri expects a
// sidecar (`binaries/csm-hook-<target triple>.exe`). The installer then
// places it next to csm.exe as `csm-hook.exe`.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const app = join(dirname(fileURLToPath(import.meta.url)), "..");
const root = join(app, "..");
const triple = execFileSync("rustc", ["--print", "host-tuple"], { encoding: "utf8" }).trim();

execFileSync("cargo", ["build", "--release", "-p", "csm-hook"], { cwd: root, stdio: "inherit" });
const dest = join(app, "src-tauri", "binaries");
mkdirSync(dest, { recursive: true });
copyFileSync(join(root, "target", "release", "csm-hook.exe"), join(dest, `csm-hook-${triple}.exe`));
console.log(`staged csm-hook for ${triple}`);
