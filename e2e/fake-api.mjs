// Stands in for the Rust server when the Studio itself asks. It answers in the real format.
// Pages choose their answer: the session cookie names a person, and the start of the address names an installation.
// What the browser asks is answered by each test, because the Studio's address has no API behind it here.
import { createServer } from "node:http";

import { content } from "./fake-content.mjs";

const HEALTH = {
  ready: [200, { redis: "up" }],
  "redis-down": [200, { redis: "down" }],
  "redis-off": [200, { redis: "off" }],
  "database-down": [503, { error: { code: "unavailable", message: "Not available.", request_id: "test" } }],
  broken: [200, "not json"],
};
let health = "ready";

const problem = (status, code) => [status, { error: { code, message: "For developers.", request_id: "test-request" } }];

const PERSON = {
  id: "0199f000-0000-7000-8000-000000000001",
  name: "Your Name",
  email: "you@example.com",
  email_confirmed: true,
  installation_owner: true,
  two_step_missing: false,
};
const PEOPLE = {
  owner: {},
  unconfirmed: { email_confirmed: false },
  changing: { new_email: "new@example.com" },
  missing: { two_step_missing: true },
  late: {},
  member: { installation_owner: false },
  plain: { installation_owner: false },
  plainlate: { installation_owner: false },
  empty: { installation_owner: false },
  long: {
    name: "Maximiliane ".repeat(6).trim(),
    email: `${"a".repeat(60)}@${"long-company-name.".repeat(6)}example.com`,
  },
};

const PASSKEY = "0199f000-0000-7000-8000-000000000071";
const CONNECTED = "0199f000-0000-7000-8000-000000000072";
const SECURITY = {
  two_step: { required: true, added_at: "2026-10-04T09:30:00Z", recovery_codes_left: 8 },
  passkeys: [
    { id: PASSKEY, name: "My laptop", added_at: "2026-10-04T09:30:00Z", last_used_at: "2026-10-05T09:30:00Z" },
  ],
  passkeys_possible: true,
  connected_accounts: [
    {
      id: CONNECTED,
      provider: "google",
      label: "you@example.com",
      added_at: "2026-10-04T09:30:00Z",
      last_used_at: null,
    },
  ],
  providers: ["google", "github"],
  devices: 3,
  refused_at: "2026-10-05T22:40:00Z",
  checked: true,
};
const OPTIONAL = { ...SECURITY.two_step, required: false };
const OFF = { required: false, added_at: null, recovery_codes_left: 0 };
/** What the security of a person looks like when it differs from SECURITY. "late" means: the last check is too old. */
const SECURITIES = {
  late: { checked: false },
  member: { two_step: OPTIONAL },
  plain: { two_step: OFF, devices: 1, refused_at: null, passkeys: [], connected_accounts: [] },
  plainlate: { two_step: OFF, checked: false, passkeys_possible: false, connected_accounts: [], providers: [] },
  empty: { two_step: { ...OPTIONAL, recovery_codes_left: 0 } },
};

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const DEVICES = [
  ["Firefox on Linux", "203.0.113.7", true],
  ["Safari on iPhone", "2001:db8:85a3:1234:5678:8a2e:370:7334", false],
  ["Unknown device", "198.51.100.23", false],
].map(([name, address, current], index) => ({
  id: id(index + 1),
  name,
  address,
  signed_in_at: "2026-10-04T09:30:00Z",
  last_seen_at: "2026-10-05T09:30:00Z",
  current,
}));
const ACTIONS = [
  "sign_in.with_code",
  "sign_in.with_passkey",
  "sign_in.refused",
  "two_step.reset_on_server",
  "password.changed",
  "from.the.future",
];
const EVENTS = ACTIONS.map((action, index) => ({
  id: id(100 - index),
  at: "2026-10-05T22:40:00Z",
  action,
  device: "Firefox on Linux",
  address: index ? "203.0.113.7" : "2001:db8:85a3:1234:5678:8a2e:370:7334",
}));

const DAY = 86_400_000;
const inDays = (days) => new Date(Date.now() + days * DAY).toISOString();
const PERMISSIONS = [
  "project.read",
  "project.settings.update",
  "members.read",
  "members.invite",
  "members.remove",
  "roles.manage",
  "websites.read",
  "websites.manage",
  "environments.manage",
  "keys.read",
  "keys.manage",
  "webhooks.manage",
  "apps.manage",
  "types.manage",
  "content.read",
  "content.create",
  "content.update",
  "content.review",
  "content.publish",
  "content.delete",
  "media.upload",
  "media.delete",
];
const PROJECT = {
  slug: "example-site-7k2m",
  name: "Example site",
  state: "active",
  state_since: "2026-10-04T09:30:00Z",
  role: "Owner",
  owner: true,
  permissions: PERMISSIONS,
  owners: ["Your Name", "Second Owner"],
};
const LONG = "Maximiliane-".repeat(6) + "name";
const VIEWER = { role: "Viewer", owner: false, permissions: ["project.read", "content.read"] };
/** Each project shows one situation. */
const PROJECTS = {
  "example-site-7k2m": {},
  "second-project-a1b2": { name: "Second project", ...VIEWER },
  "third-project-c3d4": { name: "Third project", state: "archived" },
  "fourth-project-e5f6": { name: "Fourth project", state: "suspended" },
  "new-project-g7h8": { name: "New project", owners: ["Your Name"] },
  "long-project-i9j0": { name: LONG, owners: [LONG, LONG] },
  "codes-project-k1l2": { name: "Codes project" },
};
const ROLE = { description: "", owner: false, members: 0, permissions: [], needs_two_step: false, yours_to_give: true };
const ROLES = [
  { name: "Owner", description: "Runs the project, its people and its ownership.", owner: true, members: 2 },
  { name: "Admin", description: "Manages people, roles, websites and settings.", members: 1, permissions: PERMISSIONS },
  {
    name: "Editor",
    description: "Writes and publishes content.",
    members: 1,
    permissions: ["project.read", "content.read"],
  },
  { name: "Guest", description: "Nobody has it.", permissions: ["project.read"] },
].map((role, index) => ({ ...ROLE, id: id(20 + index), needs_two_step: index < 2, ...role }));
const MEMBERS = [
  { id: PERSON.id, name: "Your Name", email: "you@example.com", role: "Owner", owner: true, two_step: true },
  { id: id(31), name: "Content Editor", email: "editor@example.com", role: "Editor", owner: false, two_step: false },
  { id: id(32), name: LONG, email: `${LONG}@example.com`, role: "Admin", owner: false, two_step: true },
].map((member) => ({
  ...member,
  role_id: ROLES.find(({ name }) => name === member.role).id,
  joined_at: "2026-10-04T09:30:00Z",
}));
const WEBSITE = {
  readable: null,
  environment: "production",
  state: "waiting",
  wait_ends_at: inDays(6),
  verified_at: null,
  checked_at: "2026-10-05T09:30:00Z",
  found: "nothing",
  missing_since: null,
  ended_at: null,
  answers: null,
  answer_checked_at: null,
  record_value: "token=EXAMPLEVALUE00000000000000000000000000000000 expiry=never",
};
const VERIFIED = {
  state: "verified",
  verified_at: "2026-10-04T09:30:00Z",
  answers: true,
  answer_checked_at: WEBSITE.checked_at,
};
const WEBSITES = [
  { host: "www.example.com", ...VERIFIED, found: null },
  { host: "preview.example.com", ...VERIFIED, environment: "development", missing_since: inDays(-2) },
  { host: "xn--bcher-kva.example", readable: "b\u00fccher.example" },
  { host: "taken.example.com", state: "taken", found: null },
  { host: `${"long-name.".repeat(12)}example.com`, state: "ended", ended_at: inDays(-1) },
].map((website, index) => ({
  ...WEBSITE,
  id: id(40 + index),
  record_name: `_rushwork-challenge.${website.host}`,
  ...website,
}));
const KEYS = [
  { name: "Website, server", kind: "secret", drafts: true, last_used_at: inDays(-1), ends_at: inDays(180) },
  { name: "Website, browser", kind: "public", ends_at: null },
  { name: LONG, kind: "secret", environment: "development", ends_at: inDays(10) },
].map((key, index) => ({
  id: id(50 + index),
  environment: "production",
  shown: `rw_${key.kind.slice(0, 3)}_EXAMPLE${index}...`,
  drafts: false,
  created_by: "Your Name",
  created_at: "2026-10-04T09:30:00Z",
  last_used_at: null,
  ...key,
}));
const ENVIRONMENTS = ["production", "development", "staging"].map((kind, index) => ({
  id: id(60 + index),
  kind,
  archived_at: null,
  websites: index ? 1 : 3,
  keys: 1,
  preview_origin: index === 2 ? null : "http://localhost:8100",
}));

const EVERY_EVENT = [
  "entry.created",
  "entry.saved",
  "entry.deleted",
  "entry.restored",
  "entry.published",
  "entry.unpublished",
  "review.asked",
  "review.decided",
];
const WEBHOOKS = [
  { name: "Build the website again" },
  { name: "Chat messages", off: "failing", worked_at: null, environment: "staging", events: EVERY_EVENT },
  { name: LONG, url: `https://www.example.com/${"long-path/".repeat(12)}`, off: "gone" },
  { name: "Old one", off: "person", created_by: null },
].map((webhook, index) => ({
  id: id(200 + index),
  url: "https://www.example.com/api/rushwork",
  environment: "production",
  events: ["entry.published", "entry.unpublished"],
  off: null,
  worked_at: "2026-10-05T22:40:00Z",
  created_at: "2026-10-04T09:30:00Z",
  created_by: "Your Name",
  ...webhook,
}));
const MESSAGES = [
  { event: "webhook.test", state: "waiting", tries: 0, status: null, tried_at: null },
  { event: "entry.published" },
  { event: "review.decided", state: "waiting", tries: 3, status: null, problem: "no_answer" },
  { event: "from.the.future", state: "failed", tries: 14, status: 500, problem: "refused" },
].map((message, index) => ({
  id: id(210 + index),
  created_at: "2026-10-05T22:40:00Z",
  tried_at: "2026-10-05T22:40:00Z",
  state: "delivered",
  tries: 1,
  status: 204,
  problem: null,
  body: JSON.stringify({ type: message.event, data: { entry: id(120), type: "article", number: 3 } }),
  ...message,
}));
const FOR_APPS = PERMISSIONS.filter(
  (word) => word === "project.read" || (/^(content|media|types)/.test(word) && word !== "content.review"),
);
const APPS = [
  { name: "Translation service", permissions: ["content.read", "content.update"] },
  { name: LONG, permissions: FOR_APPS, last_used_at: null, created_by: null },
].map((app, index) => ({
  id: id(220 + index),
  description: "",
  token_start: "rw_app_4Tz9QbLm...",
  created_by: "Your Name",
  created_at: "2026-10-04T09:30:00Z",
  last_used_at: "2026-10-05T22:00:00Z",
  ...app,
}));

function inProject(slug, path) {
  const project = { ...PROJECT, slug, ...PROJECTS[slug] };
  if (!PROJECTS[slug]) return problem(404, "not_found");
  if (project.state === "suspended") return problem(403, "project_suspended");
  if (slug.startsWith("codes")) return problem(403, "two_step_required");
  const empty = slug.startsWith("new");
  const one = (list, at) => {
    const found = list.find(({ id }) => id === at);
    return found ? [200, found] : problem(404, "not_found");
  };
  const [, part = "", at, more] = path.split("?")[0].split("/");
  if (!part) return [200, project];
  const written = content(path, empty);
  if (written) return written;
  if (!project.owner && !["overview", "environments"].includes(part)) return problem(403, "permission_denied");
  switch (part) {
    case "overview":
      if (!project.owner) return [200, { environments: 2 }];
      return [
        200,
        {
          environments: 2,
          people: { members: empty ? 1 : 3, waiting_invitations: empty ? 0 : 2, without_two_step: empty ? 0 : 1 },
          websites: {
            total: empty ? 0 : 5,
            verified: empty ? 0 : 1,
            missing: empty ? [] : [{ id: id(41), host: "preview.example.com", ends_at: inDays(5) }],
          },
          keys: {
            total: empty ? 0 : 3,
            last_used_at: empty ? null : inDays(-1),
            ending: empty ? [] : [{ id: id(52), name: "Local work", ends_at: inDays(10) }],
          },
        },
      ];
    case "members":
      if (more)
        return [200, { role: "Editor", owner: at === PERSON.id, permissions: ["project.read", "content.read"] }];
      return at ? one(MEMBERS, at) : [200, { members: MEMBERS, more: false }];
    case "roles":
      return [200, { roles: ROLES }];
    case "invitations":
      return [
        200,
        {
          invitations: empty
            ? []
            : ["new.editor@example.com", `${LONG}@example.com`].map((email, index) => ({
                id: id(70 + index),
                email,
                role: "Editor",
                invited_by: "Your Name",
                expires_at: inDays(6),
              })),
        },
      ];
    case "websites":
      return at ? one(WEBSITES, at) : [200, { websites: empty ? [] : WEBSITES }];
    case "environments":
      return [200, { environments: empty ? ENVIRONMENTS.slice(0, 2) : ENVIRONMENTS }];
    case "keys":
      return at ? one(KEYS, at) : [200, { keys: empty ? [] : KEYS }];
    case "webhooks":
      if (more)
        return [200, path.includes("before") ? { messages: [], more: false } : { messages: MESSAGES, more: true }];
      return at ? one(WEBHOOKS, at) : [200, { webhooks: empty ? [] : WEBHOOKS }];
    case "apps":
      return [200, { apps: empty ? [] : APPS, may_have: FOR_APPS }];
    case "activity": {
      const words = ["project.created", "member.invited", "key.revoked_used", "website.verified", "from.the.future"];
      const events = words.map((action, index) => ({
        id: id(90 - index),
        at: "2026-10-05T22:40:00Z",
        action,
        who: index === 3 ? null : "Your Name",
        device: "Firefox on Linux",
      }));
      return [200, path.includes("before") ? { events: [], more: false } : { events, more: true }];
    }
  }
  return problem(404, "not_found");
}

function projectList(session) {
  if (session === "plain") return { projects: [], deleted: [], more: false };
  const projects = Object.entries(PROJECTS).map(([slug, project]) => {
    const { name, state, state_since, role, owner } = { ...PROJECT, ...project };
    return { slug, name, state, state_since, role, owner, members: 3, joined_at: "2026-10-04T09:30:00Z" };
  });
  const gone = { slug: "gone-m3n4", name: "Gone project", deleted_by: "Your Name", erase_at: inDays(28) };
  return { projects, deleted: [gone], more: false };
}

const SITE = {
  name: "Rushwork",
  sentence: "Structured content for your websites and apps.",
  layout: "split",
  registration_open: true,
  passkeys: true,
  providers: ["google", "github"],
  set_up: true,
};
const SITES = {
  "/centered": { layout: "centered", registration_open: false, passkeys: false, providers: [] },
  "/new": { set_up: false, registration_open: false },
  "/down": null,
};

function answer(request) {
  const place = Object.keys(SITES).find((name) => request.url.startsWith(name)) ?? "";
  const path = request.url.slice(place.length);
  if (path === "/health/ready") return HEALTH[health];
  if (place === "/down") return problem(503, "unavailable");
  if (path === "/api/v1/installation/sign-in-page") return [200, { ...SITE, ...SITES[place] }];

  const session = /__Host-cms_session=(\w+)/.exec(request.headers.cookie)?.[1];
  if (session === "down") return problem(503, "unavailable");
  if (!PEOPLE[session]) return problem(401, "not_signed_in");
  const missing = PEOPLE[session].two_step_missing;
  if (missing && path !== "/api/v1/auth/session") return problem(403, "two_step_required");
  if (path === "/api/v1/account/security") return [200, { ...SECURITY, ...SECURITIES[session] }];
  if (path === "/api/v1/auth/sessions") return [200, session === "plain" ? DEVICES.slice(0, 1) : DEVICES];
  if (path === "/api/v1/account/activity") return [200, { events: EVENTS, more: true }];
  if (path === `/api/v1/account/activity?before=${EVENTS.at(-1).id}`) return [200, { events: [], more: false }];
  if (path === "/api/v1/auth/session") return [200, { ...PERSON, ...PEOPLE[session] }];
  if (path === "/api/v1/account/profile") {
    if (session === "long") return problem(500, "internal");
    return [200, { ...PERSON, new_email: null, password_changed_at: "2026-10-04T09:30:00Z", ...PEOPLE[session] }];
  }
  if (path.startsWith("/api/v1/projects?") || path === "/api/v1/projects") return [200, projectList(session)];
  if (path.startsWith("/api/v1/installation/projects")) {
    if (!{ ...PERSON, ...PEOPLE[session] }.installation_owner) return problem(404, "not_found");
    const { projects } = projectList(session);
    return [200, { projects: projects.map((project) => ({ ...project, owners: ["Your Name"] })), more: false }];
  }
  const [, slug, rest] = /^\/api\/v1\/projects\/([^/?]+)(.*)$/.exec(path) ?? [];
  if (slug) return inProject(slug, rest);
  return problem(404, "not_found");
}

createServer((request, response) => {
  if (request.method === "POST") {
    health = request.url.slice(1);
    return response.writeHead(HEALTH[health] ? 204 : 400).end();
  }
  if (request.url.startsWith("/files/")) {
    response.writeHead(200, { "content-type": "image/svg+xml" });
    return response.end(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 9"><path fill="#7a8a99" d="M0 0h16v9H0z"/><path fill="#33404d" d="M0 6h16v3H0z"/></svg>',
    );
  }
  if (request.url.startsWith("/articles/")) {
    // A website that is connected to the preview, and one that is not.
    response.writeHead(200, { "content-type": "text/html" });
    const script = `addEventListener("message", ({ data, origin }) => {
      document.querySelector("p").textContent = origin + " " + data.type + " " + data.token;
    });
    parent.postMessage({ type: "rushwork:ready" }, "http://127.0.0.1:3100");`;
    return response.end(
      `<!doctype html><title>Website</title><p>Waiting</p><script>${request.url.endsWith("silent") ? "" : script}</script>`,
    );
  }
  const [status, body] = answer(request);
  response.writeHead(status, { "content-type": "application/json" });
  response.end(typeof body === "string" ? body : JSON.stringify(body));
}).listen(8100, "127.0.0.1");
