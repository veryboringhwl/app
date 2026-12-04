#!/usr/bin/env bun
import { spawnSync } from "node:child_process";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dir, "..");
const targetDir = join(root, "target", "dev");

const build = spawnSync("cargo", ["build", "--target-dir", targetDir], {
  cwd: root,
  stdio: "inherit",
});
if (build.error || build.status !== 0) {
  process.exit(build.status ?? 1);
}

const cli = join(
  targetDir,
  "debug",
  process.platform === "win32" ? "spicetify.exe" : "spicetify"
);
const run = spawnSync(cli, ["daemon", "start"], { cwd: root, stdio: "inherit" });
process.exit(run.status ?? 1);