#!/usr/bin/env node
// Runs the executable, from the package of this system: one of the
// optionalDependencies, the only one npm installs.
const { spawnSync } = require("node:child_process");

const system = `${process.platform}-${process.arch}`;
const packages = {
  "darwin-arm64": "html-snap-darwin-arm64/html-snap",
  "darwin-x64": "html-snap-darwin-x64/html-snap",
  "linux-arm64": "html-snap-linux-arm64/html-snap",
  "linux-x64": "html-snap-linux-x64/html-snap",
  // Windows on ARM runs x64 programs.
  "win32-arm64": "html-snap-windows-x64/html-snap.exe",
  "win32-x64": "html-snap-windows-x64/html-snap.exe",
};

function fail(message) {
  console.error(`html-snap: ${message}`);
  process.exit(1);
}

if (!packages[system]) {
  fail(
    `there is no executable for ${system}. With Rust, install it with: cargo install html-snap --features cli`,
  );
}

let executable;

try {
  executable = require.resolve(packages[system]);
} catch {
  fail(
    `the package ${packages[system].split("/")[0]} is not installed. Install html-snap again, without --omit=optional, on this system`,
  );
}

const { status, signal, error } = spawnSync(executable, process.argv.slice(2), {
  stdio: "inherit",
});

if (error) {
  fail(`could not run ${executable}: ${error.message}`);
}

if (signal) {
  process.kill(process.pid, signal);
}

process.exit(status ?? 1);
