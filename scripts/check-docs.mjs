// Every link in the documentation leads somewhere, every page is in a menu, and every setting, event, error and API group is explained.
import { readdirSync, readFileSync } from "node:fs";

const root = new URL("../content/docs/", import.meta.url);
const files = readdirSync(root, { recursive: true });
const read = (name) => readFileSync(new URL(name, root), "utf8");
const pages = new Map(
  files
    .filter((name) => name.endsWith(".mdx"))
    .map((name) => [`/docs/${name.slice(0, -4)}`.replace(/\/index$/, ""), read(name)]),
);
const anchor = (text) =>
  text
    .toLowerCase()
    .replaceAll("`", "")
    .replace(/[^a-z0-9 -]/g, "")
    .replaceAll(" ", "-");
const problems = [];

for (const [url, text] of pages) {
  if (text.includes("\u2014")) problems.push(`${url}: has an em dash`);
  for (const [, link, part] of text.matchAll(/\]\((\/docs[^)#\s]*)(?:#([^)]+))?\)/g)) {
    const target = pages.get(link);
    const headings = [...(target ?? "").matchAll(/^#{2,3} (.+)$/gm)].map(([, title]) => anchor(title));
    if (!target) problems.push(`${url}: ${link} is no page`);
    else if (part && !headings.includes(part)) problems.push(`${url}: ${link} has no part "${part}"`);
  }
}

for (const name of files.filter((name) => name.endsWith("meta.json"))) {
  const folder = name.slice(0, -"meta.json".length);
  if (folder && !pages.has(`/docs/${folder.slice(0, -1)}`)) problems.push(`${folder} has no overview`);
  const listed = JSON.parse(read(name)).pages.filter((page) => !page.startsWith("---"));
  const there = files
    .filter((file) => file.startsWith(folder) && !file.slice(folder.length).includes("/") && file !== name)
    .map((file) => file.slice(folder.length).replace(/\.mdx$/, ""));
  for (const page of there.filter((page) => !listed.includes(page))) problems.push(`${folder}${page} is in no menu`);
  for (const page of listed.filter((page) => !there.includes(page)))
    problems.push(`${name} lists ${page}, which is not there`);
}

const settings = readFileSync(new URL("../backend/.env.example", import.meta.url), "utf8");
for (const [, name] of settings.matchAll(/^(?:# )?([A-Z][A-Z_]+)=/gm)) {
  if (!pages.get("/docs/run/configuration").includes(`\`${name}\``)) problems.push(`${name} is not explained`);
}

const audit = readFileSync(new URL("../backend/src/modules/audit.rs", import.meta.url), "utf8");
for (const name of new Set(audit.match(/(?<=")[a-z_]+\.[a-z_]+(?=")/g))) {
  if (!pages.get("/docs/reference/activity").includes(`\`${name}\``))
    problems.push(`the event ${name} is not explained`);
}

const server = new URL("../backend/src/", import.meta.url);
const rust = readdirSync(server, { recursive: true })
  .filter((name) => name.endsWith(".rs"))
  .map((name) => readFileSync(new URL(name, server), "utf8"))
  .join("\n");
const codes = [...rust.matchAll(/(?:StatusCode::[A-Z_]+,|Error::Conflict\()\s*"([a-z_]+)"/g)].map(([, code]) => code);
if (codes.length < 30) problems.push("the error codes were not found in the server");
for (const code of new Set(codes)) {
  // Only the command `suspend-account` can meet this one.
  if (code === "server_owner") continue;
  if (!pages.get("/docs/reference/errors").includes(`\`${code}\``)) problems.push(`the error ${code} is not explained`);
}

const { paths } = JSON.parse(readFileSync(new URL("../content/openapi.json", import.meta.url), "utf8"));
const groups = new Set(Object.values(paths).flatMap((path) => Object.values(path).flatMap(({ tags }) => tags)));
for (const group of groups) {
  if (![...pages.values()].some((text) => text.includes(`\napi: ${group}\n`)))
    problems.push(`no page shows the API group "${group}"`);
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`${pages.size} pages, all links and settings are right`);
