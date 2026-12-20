// Publishes the packages in packages/npm/dist, made by build.mjs. Versions already
// published are skipped, so it can run again after a failure.
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("dist", import.meta.url));
// `html-snap` goes last: it needs the others.
const names = readdirSync(dist).sort((a, b) => (a === "html-snap") - (b === "html-snap"));

for (const name of names) {
  const { version } = JSON.parse(readFileSync(join(dist, name, "package.json"), "utf8"));
  const response = await fetch(`https://registry.npmjs.org/${name}/${version}`);

  if (response.ok) {
    console.log(`${name} ${version} is already published`);
    continue;
  }

  if (response.status !== 404) {
    throw new Error(`could not look up ${name} ${version}: ${response.status}`);
  }

  const args = ["publish", "--access", "public", ...process.argv.slice(2)];
  const { status } = spawnSync("npm", args, { cwd: join(dist, name), stdio: "inherit" });

  if (status !== 0) {
    process.exit(status ?? 1);
  }
}
