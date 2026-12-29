import { bodyOf, read } from "@/lib/api-reference";

const ID = "0199f3c2-5d1e-7a40-9a51-2f6d1c0b7e11";
const DAY = "2026-12-29";

/** Where the description of the server names no example of its own. */
const MADE_UP = {
  document: { title: "Opening hours", address: "opening-hours" },
  content: { title: "Opening hours", address: "opening-hours" },
  descriptions: { en: "Boats in the harbour" },
  name: "Alex Example",
  title: "Opening hours",
  email: "alex@example.com",
  new_email: "alex.new@example.com",
  description: "What it is for.",
  help: "Shown below the field.",
  role: "Editor",
  slug: "north-site-7k2m",
  languages: "en",
  language: "en",
  events: "entry.published",
  owners: "Alex Example",
  key: "rw_sec_...",
  more: false,
  state: "ready",
  status: 200,
  two_step_missing: false,
  project: "North site",
  host: "www.example.com",
  sentence: "The content of North Harbour",
  note: "Please check the prices.",
  answer: "The prices are right.",
  url: "https://cms.example.com/...",
  preview_origin: "https://www.example.com",
  type: "article",
  number: 4,
  total: 1,
  page: 1,
  per_page: 20,
  bytes: 482133,
  width: 1600,
  height: 900,
};
const A_PERSON = /(_by|^who)$/;
// They hold something only after a mistake, a removal or an end.
const NOT_YET =
  /^(deleted|erase|retired|archived|ended|refused)_at$|^(problem|failed|off|missing_since|new_email|note)$/;

const canBeMissing = ({ type, oneOf = [] }) =>
  [type].flat().includes("null") || oneOf.some(({ type }) => type === "null");

/** A value that fits. With `asked`, fields that can be left out are left out. */
function exampleOf(schema, name, asked, depth = 0) {
  const known = read(schema);
  if (!known || depth > 6) return undefined;
  if (known.example !== undefined) return known.example;
  if (!asked && NOT_YET.test(name) && canBeMissing(schema)) return null;
  const inside = (part, key = name) => exampleOf(part, key, asked, depth + 1);
  if (known.allOf) return Object.assign({}, ...known.allOf.map((part) => inside(part)));
  const either = known.oneOf ?? known.anyOf;
  if (either) return inside(either.find(({ type }) => type !== "null"));
  if (known.enum) return known.enum.includes(MADE_UP[name]) ? MADE_UP[name] : known.enum[0];
  if (known.type === "array") return [inside(known.items)].filter((item) => item !== undefined);
  if (known.properties) {
    const { required = [], properties } = known;
    const shown = Object.entries(properties).filter(([key]) => !asked || required.includes(key));
    return Object.fromEntries(shown.map(([key, field]) => [key, inside(field, key)]));
  }
  if (known.format === "uuid") return ID;
  if (known.format === "date-time") return `${DAY}T10:15:00Z`;
  if (known.format === "date") return DAY;
  if (name in MADE_UP) return MADE_UP[name];
  if (A_PERSON.test(name)) return "Alex Example";
  const type = [known.type].flat().find((type) => type !== "null");
  return { string: "...", integer: 1, number: 1, boolean: true }[type] ?? {};
}

const PLACES = {
  project: "north-site-7k2m",
  type: "article",
  entry: "opening-hours",
  language: "de",
  provider: "google",
};
// The same list as `fits_an_app` in the server.
const FOR_APPS =
  /Needs `(project\.read|types\.manage|content\.(read|create|update|publish|delete)|media\.(upload|delete))`|Everyone in the project/;
const NO_ACCOUNT = /^(\/health\/|\/api\/v1\/(auth\/csrf|setup|installation\/sign-in-page))/;

export const forApps = ({ path, description = "" }) =>
  path.startsWith("/api/v1/projects/{project}") && FOR_APPS.test(description);

// What a thing with this address is called, where only its name is sent.
const NAMES = [
  [/\/fields/, "Headline"],
  [/\/types/, "Article"],
  [/\/media/, "Harbour at night.jpg"],
  [/\/projects/, "North site"],
];
const BEFORE_SIGN_IN =
  /\/(login|register|providers|setup|invitations|password\/(forgot|reset)|email\/verify|passkeys\/sign-in)/;

const lines = (parts, between) => parts.filter(Boolean).join(between);

/** A whole request. Programs get a command to copy, and what only the Studio asks is shown as it is sent. */
export function exampleRequest(endpoint) {
  const { method, path, requestBody } = endpoint;
  const address = path.replace(/\{(\w+)\}/g, (_, name) => PLACES[name] ?? ID);
  const sent = requestBody && exampleOf(bodyOf(requestBody), "", true);
  if (sent?.name === MADE_UP.name) sent.name = NAMES.find(([place]) => place.test(path))?.[1] ?? sent.name;
  const body = sent && JSON.stringify(sent, null, 2);
  const key = path.startsWith("/delivery/") ? "RUSHWORK_KEY" : forApps(endpoint) && "RUSHWORK_TOKEN";
  if (key) {
    const parts = [
      `curl https://cms.example.com${address}`,
      method !== "GET" && `--request ${method}`,
      `--header "Authorization: Bearer $${key}"`,
      body && `--json '${body}'`,
    ];
    return lines(parts, " \\\n  ");
  }
  const write = method !== "GET";
  const parts = [
    `${method} ${address}`,
    `Host: ${path.startsWith("/health/") ? "127.0.0.1:8000" : "cms.example.com"}`,
    (write || !NO_ACCOUNT.test(path)) &&
      `Cookie: __Host-cms_${BEFORE_SIGN_IN.test(path) && !path.startsWith("/api/v1/projects") ? "visitor" : "session"}=...`,
    write && "Origin: https://cms.example.com",
    write && "x-csrf-token: ...",
    body && `Content-Type: application/json\n\n${body}`,
  ];
  return lines(parts, "\n");
}

export const exampleAnswer = (schema) => JSON.stringify(exampleOf(schema, "", false), null, 2);
