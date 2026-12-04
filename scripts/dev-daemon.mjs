import { spawn, spawnSync } from "node:child_process";
import { watch } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const targetDir = join(root, "target", "dev");
const daemonBin = join(targetDir, "debug", process.platform === "win32" ? "daemon.exe" : "daemon");
const spicetify = process.env.SPICETIFY_BIN ?? "spicetify";

let child = null;
let building = false;
let pending = false;
let debounce = null;

function stopInstalled() {
  const result = spawnSync(spicetify, ["daemon", "stop"], { stdio: "inherit" });
  if (result.error) {
    console.warn(
      `[dev-daemon] could not run '${spicetify} daemon stop': ${result.error.message}`
    );
  }
}

function build() {
  const result = spawnSync(
    "cargo",
    ["build", "-p", "daemon", "--target-dir", targetDir],
    { cwd: root, stdio: "inherit" }
  );

  return !result.error && result.status === 0;
}

function start() {
  child = spawn(daemonBin, [], {
    cwd: root,
    stdio: "inherit",
    env: { ...process.env, SPICETIFY_DEV_DAEMON: "1" }
  });

  child.on("exit", (code, signal) => {
    if (code !== 0 && signal === null) {
      console.error(`[dev-daemon] exited with code ${String(code)}`);
    }
    child = null;
  });
}

function stop() {
  return new Promise((resolveStop) => {
    const current = child;
    child = null;

    if (!current || current.exitCode !== null) {
      resolveStop();
      return;
    }

    current.once("exit", resolveStop);
    current.kill();
  });
}

async function rebuild() {
  if (building) {
    pending = true;
    return;
  }

  building = true;
  await stop();

  if (build()) {
    start();
    console.log("[dev-daemon] rebuilt and running");
  } else {
    console.error("[dev-daemon] build failed; fix the error and save again");
  }

  building = false;

  if (pending) {
    pending = false;
    await rebuild();
  }
}

function isSource(path) {
  if (!path) {
    return false;
  }

  return (
    path.endsWith(".rs") ||
    path.endsWith("Cargo.toml") ||
    path.endsWith("Cargo.lock")
  );
}

function schedule(path) {
  if (!isSource(path)) {
    return;
  }

  if (debounce !== null) {
    clearTimeout(debounce);
  }

  debounce = setTimeout(() => {
    debounce = null;
    void rebuild();
  }, 250);
}

stopInstalled();

if (!build()) {
  process.exit(1);
}

start();

watch(join(root, "crates"), { recursive: true }, (_event, path) => {
  if (path && path.includes(`${join("target")}`)) {
    return;
  }

  schedule(path);
});

process.on("SIGINT", () => {
  void stop().then(() => process.exit(0));
});
