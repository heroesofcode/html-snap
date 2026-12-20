// Writes the newest version of CHANGELOG.md from the "Changelog" section in the
// description of each PR merged since the last release. Without any, the list
// made by release-plz stays.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const GROUPS = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"];
const repo = process.env.REPO;
const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: "utf8" }).trim();

// Each line, and whether it is inside a code block, where `#` is no heading.
function* scan(text) {
  let fence = null;
  for (const line of text.split("\n")) {
    const mark = line.match(/^\s*(`{3,}|~{3,})(.*)$/);
    const code = fence !== null || mark !== null;
    if (!fence && mark) fence = mark[1];
    else if (fence && mark?.[1].startsWith(fence) && !mark[2].trim()) fence = null;
    yield [line, code];
  }
}

function changelogOf(body) {
  const text = body
    .replaceAll("\r\n", "\n")
    .replace(/<!-- CURSOR_SUMMARY -->[^]*/, "")
    // Comments go, but not the ones shown in code.
    .replace(/^[ \t]*(`{3,}|~{3,}).*\n[^]*?^[ \t]*\1[`~]*[ \t]*$|`[^`\n]+`|<!--[^]*?-->/gm, part =>
      part.startsWith("<!--") ? "" : part,
    );
  const lines = [];
  let inside = false;
  for (const [line, code] of scan(text)) {
    if (!code && /^##?\s/.test(line)) inside = /^##\s+(\S+\s+)?Changelog\s*$/.test(line);
    else if (inside && (code || !line.startsWith("🤖 Generated with"))) lines.push(line);
  }
  return lines.join("\n").trim();
}

function addItems(groups, number, text) {
  let items = null;
  for (const [line, code] of scan(text)) {
    const heading = !code && line.match(/^###\s+(.*?)\s*$/);
    if (heading) {
      items = groups.get(heading[1]);
      if (!items) throw new Error(`#${number}: "${heading[1]}" is not one of ${GROUPS.join(", ")}`);
    } else if (!code && /^[-*] /.test(line)) {
      if (!items) throw new Error(`#${number}: an item of the changelog is not under a "### " heading`);
      items.push({ number, lines: [`- ${line.slice(2)}`] });
    } else if (items?.at(-1)?.number === number) {
      items.at(-1).lines.push(line);
    } else if (line.trim()) {
      throw new Error(`#${number}: the changelog has text outside of an item: ${line}`);
    }
  }
}

function render({ number, lines }) {
  const text = lines.join("\n").trimEnd();
  const url = `https://github.com/${repo}/pull/${number}`;
  if (text.includes(`(${url})`)) return text;
  const endsInCode = /^\s*(`{3,}|~{3,})\s*$/.test(text.split("\n").at(-1));
  return `${text}${endsInCode ? "\n  " : " "}([#${number}](${url}))`;
}

const last = run("git", "describe", "--tags", "--abbrev=0", "--match", "v*");
const groups = new Map(GROUPS.map(name => [name, []]));

for (const commit of run("git", "log", "--reverse", "--format=%B%x00", `${last}..HEAD`).split("\0")) {
  const message = commit.trim();
  const subject = message.split("\n")[0];
  const number = Number(subject.match(/\(#(\d+)\)$/)?.[1]);
  if (!number) continue;
  const text = changelogOf(run("gh", "pr", "view", String(number), "--repo", repo, "--json", "body", "--jq", ".body"));
  if (text) addItems(groups, number, text);
  else if (/^(feat|fix)\b|^\w+(\(.*?\))?!:|^BREAKING[ -]CHANGE:/m.test(message)) {
    console.log(`::warning::#${number} has no changelog in its description: ${subject}`);
  }
}

const sections = [...groups]
  .filter(([, items]) => items.length)
  .map(([name, items]) => `### ${name}\n\n${items.map(render).join("\n")}`);

if (!sections.length) {
  console.log("No PR has a changelog.");
  process.exit();
}

const file = readFileSync("CHANGELOG.md", "utf8");
const [start, next] = [...file.matchAll(/^## \[.*$/gm)];
const version = start?.[0].match(/^## \[(.+?)\]/)[1];
if (!version || `v${version}` === last) throw new Error(`CHANGELOG.md has no version after ${last}`);

const from = start.index + start[0].length;
const to = next?.index ?? file.length;
// An introduction written by hand stays, until release-plz makes the version again.
const intro = file.slice(from, to).split(/^### /m)[0].trim();
const link = `**Full Changelog**: https://github.com/${repo}/compare/${last}...v${version}`;
const section = [intro, ...sections, link].filter(Boolean).join("\n\n");

writeFileSync("CHANGELOG.md", `${file.slice(0, from)}\n\n${section}\n${next ? "\n" : ""}${file.slice(to)}`);
console.log(`Wrote the changelog of ${version}.`);
