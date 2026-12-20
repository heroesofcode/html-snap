// Makes the npm packages from the files of a release:
//
//   node packages/npm/build.mjs <folder with the html-snap-*.tar.gz and .zip files>
//
// They go to packages/npm/dist, one folder each, with the version in Cargo.toml.
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const root = join(here, "../..");
const dist = join(here, "dist");

const SYSTEMS = [
  { target: "aarch64-apple-darwin", os: "darwin", cpu: ["arm64"] },
  { target: "x86_64-apple-darwin", os: "darwin", cpu: ["x64"] },
  { target: "aarch64-unknown-linux-musl", os: "linux", cpu: ["arm64"] },
  { target: "x86_64-unknown-linux-musl", os: "linux", cpu: ["x64"] },
  { target: "x86_64-pc-windows-msvc", os: "win32", cpu: ["x64", "arm64"] },
];

if (!process.argv[2]) {
  console.error("usage: node packages/npm/build.mjs <folder with the files of a release>");
  process.exit(1);
}

const files = resolve(process.argv[2]);
const version = readFileSync(join(root, "Cargo.toml"), "utf8").match(/^version = "(.+)"$/m)[1];
const main = JSON.parse(readFileSync(join(here, "html-snap/package.json"), "utf8"));
const writeJson = (path, value) => writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);

rmSync(dist, { recursive: true, force: true });
main.version = version;
main.optionalDependencies = {};

for (const { target, os, cpu } of SYSTEMS) {
  // npm takes `html-snap-win32-x64` for spam.
  const name = `html-snap-${os === "win32" ? "windows" : os}-${cpu[0]}`;
  const folder = join(dist, name);
  const executable = os === "win32" ? "html-snap.exe" : "html-snap";
  mkdirSync(folder, { recursive: true });

  if (os === "win32") {
    execFileSync("unzip", ["-q", "-o", join(files, `html-snap-${target}.zip`), executable, "-d", folder]);
  } else {
    execFileSync("tar", ["-xzf", join(files, `html-snap-${target}.tar.gz`), "-C", folder, executable]);
    chmodSync(join(folder, executable), 0o755);
  }

  copyFileSync(join(root, "LICENSE"), join(folder, "LICENSE"));
  writeFileSync(
    join(folder, "README.md"),
    `# ${name}\n\nThe executable of [html-snap](https://www.npmjs.com/package/html-snap) for ${os} (${cpu.join(", ")}). Install \`html-snap\` instead.\n`,
  );
  writeJson(join(folder, "package.json"), {
    name,
    version,
    description: `The html-snap executable for ${os} (${cpu.join(", ")})`,
    license: main.license,
    homepage: main.homepage,
    repository: main.repository,
    files: [executable],
    os: [os],
    cpu,
    preferUnplugged: true,
  });
  main.optionalDependencies[name] = version;
}

const folder = join(dist, "html-snap");
cpSync(join(here, "html-snap"), folder, { recursive: true });
copyFileSync(join(root, "LICENSE"), join(folder, "LICENSE"));
copyFileSync(join(root, "README.md"), join(folder, "README.md"));
writeJson(join(folder, "package.json"), main);
console.log(`packages/npm/dist: html-snap ${version} and ${SYSTEMS.length} packages with executables`);
