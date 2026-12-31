// Types, entries and versions for fake-api.mjs, in the real format of the server.
import { readFileSync } from "node:fs";

// What a real server answered.
const KINDS = JSON.parse(readFileSync(new URL("field-kinds.json", import.meta.url), "utf8"));
const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const DAY = 86_400_000;
const inDays = (days) => new Date(Date.now() + days * DAY).toISOString();
const LONG = "Maximiliane-".repeat(6) + "name";

let next = 200;
const field = (key, shape, more = {}) => ({
  id: id(next++),
  key,
  name: key[0].toUpperCase() + key.slice(1).replaceAll("_", " "),
  help: "",
  shape: typeof shape === "string" ? { kind: shape } : shape,
  required: false,
  localized: false,
  settings: {},
  retired_at: null,
  ...more,
});
const own = { localized: true };

const ALL_BLOCKS = ["header", "list", "checklist", "quote", "image", "table", "code", "delimiter"];

export const TYPES = [
  {
    kind: "collection",
    key: "article",
    name: "Article",
    description: "News and stories.",
    preview_path: "/articles/{slug}",
    entries: 3,
    fields: [
      field(
        "title",
        { kind: "text", longest: 120 },
        { ...own, required: true, help: "Short, and without a full stop." },
      ),
      field("address", "slug", own),
      field("teaser", { kind: "long_text", longest: 300 }, own),
      field("body", { kind: "rich_text", blocks: ALL_BLOCKS, form: "blocks" }, own),
      field(
        "price",
        { kind: "number", whole: false, least: 0, most: null },
        { settings: { unit: "KES", filter: true } },
      ),
      field("featured", "yes_no"),
      field("day", "date"),
      field("starts_at", "date_time"),
      field("emphasis", {
        kind: "choice",
        many: false,
        options: [
          { key: "quiet", name: "Quiet" },
          { key: "strong", name: "Strong" },
        ],
      }),
      field("topics", { kind: "choice", many: true, options: [{ key: "news", name: "News" }] }),
      field("source", "link"),
      field("related", { kind: "reference", types: ["article"], many: true }),
      field("pictures", { kind: "media", kinds: ["image", "video"], many: true }),
      field("lead_quote", { kind: "component", component: "quote", many: false }, own),
      field("sections", { kind: "blocks", components: ["quote", "gallery"] }, own),
      field("old_color", "text", { retired_at: "2026-10-04T09:30:00Z" }),
    ],
  },
  { kind: "single", key: "settings", name: "Settings", description: "", entries: 1, fields: [field("name", "text")] },
  { kind: "collection", key: "empty", name: "Empty type", description: "", entries: 0, fields: [] },
  {
    kind: "component",
    key: "quote",
    name: "Quote",
    description: "",
    entries: 0,
    fields: [field("text", "long_text", { required: true }), field("person", "text")],
  },
  {
    kind: "component",
    key: "gallery",
    name: "Gallery",
    description: "",
    entries: 0,
    fields: [field("quotes", { kind: "component", component: "quote", many: true })],
  },
  {
    kind: "collection",
    key: "notice",
    name: "Notice",
    description: "",
    needs_review: true,
    entries: 2,
    fields: [field("title", "text", { ...own, required: true }), field("size", { kind: "number", whole: false })],
  },
].map((type, index) => ({
  id: id(100 + index),
  plural: "",
  preview_path: null,
  needs_review: false,
  version: type.fields.length ? 2 : 0,
  changed_at: "2026-10-05T22:40:00Z",
  archived_at: null,
  ...type,
}));

const inDraft = ({ retired_at, ...field }) => ({ ...field, retired: Boolean(retired_at) });
const note = (field, change, more) => ({
  ...{ id: field.id, key: field.key, name: field.name },
  changes: [change],
  old_key: null,
  settings: [],
  ...more,
});
const NOTICE_TYPE = TYPES[5];
const ADDED = { ...inDraft(field("urgent", "yes_no", { settings: { default: false } })), id: id(260) };
const SIZE = { ...inDraft(NOTICE_TYPE.fields[1]), shape: { kind: "decimal", places: 2 } };
export const DRAFT = {
  type_id: NOTICE_TYPE.id,
  revision: 4,
  based_on: 2,
  fields: [{ ...inDraft(NOTICE_TYPE.fields[0]), key: "headline" }, SIZE, ADDED],
  changes: [
    note({ ...NOTICE_TYPE.fields[0], key: "headline" }, "renamed", { old_key: "title" }),
    note(SIZE, "kind_changed", { settings: ["kind", "places", "whole"] }),
    note(ADDED, "new"),
  ],
  moved: false,
  changed_at: "2026-10-05T22:50:00Z",
  changed_by: "Second Owner",
};

const job = (number, more) => ({
  id: id(270 + number),
  kind: "fill",
  version: 2,
  field_id: NOTICE_TYPE.fields[0].id,
  environment: null,
  state: "finished",
  total: 128,
  done: 128,
  skipped: 0,
  problem: null,
  created_at: "2026-10-05T22:40:00Z",
  ended_at: "2026-10-05T22:41:00Z",
  stopped_by: null,
  entries: [],
  ...more,
});
const JOBS = [
  job(0, { state: "stopped", done: 84, stopped_by: "Your Name" }),
  job(1, { kind: "clean", field_id: null, environment: "production" }),
  job(2, {
    ...{ kind: "unique", environment: "development", state: "failed", problem: "same_values" },
    entries: [
      { id: id(1), title: "Table lamp" },
      { id: id(2), title: null },
    ],
  }),
  job(3, { kind: "filter", field_id: NOTICE_TYPE.fields[1].id, environment: "production" }),
];

function types(at, more, last, { empty, manages, search }) {
  if (!at) {
    const { type_id, revision, changes, changed_at, changed_by } = DRAFT;
    const drafts =
      empty || !manages || search.has("environment")
        ? []
        : [{ type_id, revision, changes: changes.length, changed_at, changed_by }];
    return [200, { types: empty ? [] : TYPES, drafts }];
  }
  const type = TYPES.find(({ id }) => id === at);
  if (!type) return problem(404, "not_found");
  const { version } = type;
  switch (more) {
    case "draft":
      return type.id === DRAFT.type_id && manages ? [200, DRAFT] : problem(404, "not_found");
    case "schema":
      return [200, { $schema: "https://json-schema.org/draft/2020-12/schema", title: type.name, type: "object" }];
    case "uses":
      return [
        200,
        {
          types: type.kind === "component" ? [{ ...TYPES[0], field: "lead_quote", field_name: "Lead quote" }] : [],
          entries: type.entries,
          environments: ["development", "production"].slice(0, version).map((environment, index) => ({
            environment,
            version: version - index,
          })),
          websites: type.key === "article" ? [{ host: "www.example.com", environment: "production" }] : [],
          keys: 2,
          apps: 1,
        },
      ];
    case "jobs":
      return [200, { jobs: type.key === "notice" ? JOBS : [] }];
    case "versions": {
      const about = (number) => ({
        number,
        published_at: "2026-10-05T22:40:00Z",
        published_by: number === 1 ? null : "Your Name",
      });
      const first = type.fields.slice(0, -1).map(inDraft);
      if (last) {
        const fields = last === "1" ? first : type.fields.map(inDraft);
        return Number(last) > version ? problem(404, "not_found") : [200, { ...about(Number(last)), fields }];
      }
      const all = [
        {
          ...about(2),
          changes: type.fields.slice(-1).map((field) => note(field, "new")),
          moved: false,
          fields: type.fields.length,
          used_in: ["development"],
        },
        { ...about(1), changes: null, moved: false, fields: first.length, used_in: ["production"] },
      ];
      return [200, { versions: version ? all : [], more: false }];
    }
  }
  return problem(404, "not_found");
}

const LANGUAGES = [
  { code: "en", main: true, entries: 4 },
  { code: "de", main: false, entries: 1 },
  { code: "pt-BR", main: false, entries: 0 },
];

const live = (environment, language, number, published_by = "Your Name") => ({
  environment,
  language,
  number,
  published_at: "2026-10-05T22:41:00Z",
  published_by,
});
const plan = (number, more) => ({
  id: id(180 + number),
  entry: id(125),
  title: "A notice to approve",
  action: "publish",
  environment: "production",
  language: "en",
  number: 1,
  at: inDays(number),
  planned_by: "Your Name",
  failed: null,
  ...more,
});
const PLANS = [
  plan(-1, { failed: "review_needed" }),
  plan(3, { action: "unpublish", number: null, environment: "staging", planned_by: null }),
  plan(9, { entry: id(122), title: LONG }),
];
const ENTRY = {
  type: "article",
  review_asked: false,
  languages: ["en"],
  state: "draft",
  live: [],
  changed_at: "2026-10-05T22:40:00Z",
  changed_by: "Your Name",
  deleted_at: null,
  erase_at: null,
};
const ENTRIES = [
  {
    title: "A story about weaving",
    languages: ["de", "en"],
    state: "changed",
    live: [live("production", "en", 2), live("production", "de", 1, null), live("staging", "en", 3)],
  },
  { title: null },
  { title: LONG, changed_by: null },
  { title: "Site settings", type: "settings", state: "live", live: [live("production", "en", 1)] },
  { title: "A deleted story", deleted_at: inDays(-2), erase_at: inDays(28) },
  { title: "A notice to approve", type: "notice", review_asked: true, changed_by: "Second Owner" },
  { title: "My own notice", type: "notice" },
].map((entry, index) => ({ ...ENTRY, id: id(120 + index), ...entry }));

const changed = (name, change, more) => ({ name, change, required: false, ...more });
const [ARTICLE, , , QUOTE, , NOTICE] = TYPES;
const aboutType = ({ id, key, name, kind }, more) => ({
  id,
  key,
  name,
  kind,
  state: "changed",
  fields: 15,
  changes: [],
  ...more,
});
const MOVED_TYPES = [
  aboutType(ARTICLE, { changes: [changed("Teaser", "new"), changed("Old color", "retired")] }),
  aboutType(NOTICE, { state: "new", fields: 1 }),
  aboutType(
    { ...QUOTE, name: LONG },
    {
      changes: [
        changed(LONG, "changed"),
        changed("Person", "restored"),
        changed("Source", "gone"),
        changed("Price", "renamed"),
        changed("Size", "kind_changed"),
      ],
    },
  ),
];
const inLanguage = (language, number, before = null) => ({ language, number, before });
const aboutEntry = (index, state, languages, needs = []) => ({
  id: ENTRIES[index].id,
  title: ENTRIES[index].title,
  type: ENTRIES[index].type,
  state,
  languages,
  published_at: "2026-10-05T22:40:00Z",
  needs,
});
const MOVED_ENTRIES = [
  aboutEntry(0, "changed", [inLanguage("en", 3, 2), inLanguage("de", 1, 1)], ["article"]),
  aboutEntry(1, "new", [inLanguage("en", 1)], ["article"]),
  aboutEntry(2, "new", [inLanguage("en", 1)]),
  aboutEntry(5, "new", [inLanguage("en", 1)], ["notice"]),
];

/** What development has and `to` does not. */
export function differences(empty, to) {
  if (empty) {
    const all = TYPES.map((type) => aboutType(type, { state: "new", fields: type.fields.length }));
    return { types: all, same_types: 0, entries: [], more: false, same_entries: 0, only_there: 0 };
  }
  const types = to === "development" ? [] : MOVED_TYPES;
  return { types, same_types: 3, entries: MOVED_ENTRIES, more: false, same_entries: 124, only_there: 1 };
}

const FAILED = [
  { problem: "review_needed", entry: id(125), title: "A notice to approve", language: "en", number: 1, can_add: false },
  { problem: "permission_denied", can_add: false },
];
const RELEASES = [
  { state: "running", entries: 3, done: 2, finished_at: null },
  { state: "failed", types: 0, entries: 2, problems: FAILED },
  { types: 5, entries: 40 },
  { state: "waiting", types: 1, entries: 0, to: "staging", started_by: null, finished_at: null },
  { state: "failed", types: 1, entries: 0, problems: [{ problem: "from_the_future", can_add: false }] },
].map((release, index) => ({
  id: id(230 + index),
  number: 5 - index,
  from: "development",
  to: "production",
  state: "finished",
  types: 1,
  entries: 3,
  done: 0,
  started_by: "Second Owner",
  started_at: "2026-10-05T22:40:00Z",
  finished_at: "2026-10-05T22:41:00Z",
  problems: [],
  ...release,
}));

function releases(at, search, empty) {
  if (!at) {
    const rows = empty || search.has("before") ? [] : RELEASES;
    return [200, { releases: rows, more: rows.length > 0 }];
  }
  const release = RELEASES.find(({ id }) => id === at);
  if (!release) return problem(404, "not_found");
  const moved = MOVED_ENTRIES.map(({ id, title, type, languages: [{ language, number }] }) => ({
    ...{ id, title, type, language, number },
  }));
  return [
    200,
    {
      ...release,
      moved_types: release.types ? MOVED_TYPES : [],
      moved_entries: release.entries ? moved : [],
    },
  ];
}

const REVIEW = {
  language: "en",
  number: 1,
  state: "asked",
  note: "Is the date in the second line right?",
  asked_by: "Second Owner",
  asked_at: "2026-10-05T22:45:00Z",
  answer: "",
  decided_by: null,
  decided_at: null,
};

const text = (id, text) => ({ id, type: "paragraph", data: { text: [{ text }] } });
const NEWEST = {
  title: "A story about weaving",
  address: "a-story-about-weaving",
  teaser: "Two strands, over and under.",
  body: {
    blocks: [
      text("t1", "Hello world"),
      { id: "t2", type: "header", data: { text: [{ text: "Opening hours" }], level: 2 } },
      {
        id: "t3",
        type: "list",
        data: { style: "unordered", items: [{ content: [{ text: "Monday" }], items: [] }] },
      },
    ],
  },
  price: 3.5,
  featured: true,
  day: "2026-12-29",
  starts_at: "2026-12-30T09:15:00Z",
  emphasis: "strong",
  related: [id(121), id(199)],
  pictures: [id(140), id(149)],
  lead_quote: { _type: "quote", text: "Over and under." },
  sections: [
    { _type: "quote", _key: "a1", text: "First quote", person: "Someone" },
    { _type: "gallery", _key: "b2", quotes: [{ _type: "quote", _key: "c3", text: "Inside" }] },
  ],
};
const FIRST = { title: "A story", body: { blocks: [text("t1", "Hello")] }, sections: [NEWEST.sections[1]] };

const FILES = "http://127.0.0.1:8100/files/";
const FILE = {
  state: "ready",
  problem: null,
  kind: "file",
  content_type: "application/zip",
  bytes: 1_530_000,
  width: null,
  height: null,
  sizes: [],
  descriptions: {},
  uploaded_at: "2026-10-05T22:40:00Z",
  uploaded_by: "Your Name",
  visibility: "private",
  poster: null,
  seconds: null,
  captions: {},
  note: "",
  tags: [],
  folder: null,
  revision: 1,
  checksum: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  scanned_at: "2026-10-05T22:41:00Z",
  waits_for_scanner: false,
  deleted_at: null,
  erase_at: null,
};
const REFUSED = {
  ...{ state: "refused", problem: "unknown_kind", kind: null, content_type: null, url: null },
  ...{ checksum: null, scanned_at: null },
};
const DELETED = { deleted_at: "2026-10-05T22:40:00Z", erase_at: inDays(21), folder: id(160) };
const PICTURE = { kind: "image", content_type: "image/jpeg", width: 1600, height: 900 };
const MEDIA = [
  {
    ...{ ...PICTURE, name: "Harbour.jpg", descriptions: { en: "Boats at night" }, tags: ["night", "summer"] },
    ...{ visibility: "public", folder: id(161) },
  },
  { ...PICTURE, name: `${LONG}.jpg`, uploaded_by: null, scanned_at: null },
  { name: "Film.mp4", kind: "video", content_type: "video/mp4", seconds: 75, waits_for_scanner: true },
  { name: "Voice.mp3", kind: "audio", content_type: "audio/mpeg", seconds: 3700 },
  { name: "Prices.pdf", content_type: "application/pdf" },
  { name: "drawing.svg", ...REFUSED },
  { name: "Waiting.jpg", ...REFUSED, state: "waiting", problem: null },
  { ...PICTURE, ...DELETED, name: "Old harbour.jpg" },
  { ...DELETED, name: "Invoice.zip", problem: "infected", url: null, folder: null },
].map((file, index) => ({
  ...FILE,
  id: id(140 + index),
  url: `${FILES}${index}`,
  ...file,
  sizes: file.kind === "image" ? [320, 640, 1280].map((width) => ({ width, url: `${FILES}${index}-${width}` })) : [],
}));

const problem = (status, code) => [status, { error: { code, message: "For developers.", request_id: "test-request" } }];

const FOLDERS = [
  { id: id(160), parent: null, name: "Website", files: 0 },
  { id: id(161), parent: id(160), name: "Harbour", files: 1 },
  { id: id(162), parent: id(161), name: LONG, files: 0 },
  { id: id(163), parent: null, name: "Press", files: 0 },
];
const isUsable = ({ state, deleted_at }) => state === "ready" && !deleted_at;

function tree(empty) {
  const files = empty ? [] : MEDIA.filter(isUsable);
  const of = (kind) => files.filter((file) => file.kind === kind).length;
  const counts = {
    ...{ all: files.length, image: of("image"), video: of("video"), audio: of("audio"), file: of("file") },
    ...{ unfiled: files.filter(({ folder }) => !folder).length, trash: empty ? 0 : 2 },
  };
  const tags = ["night", "summer"].map((name) => ({ name, files: 1 }));
  return [200, { folders: empty ? [] : FOLDERS, counts, tags: empty ? [] : tags }];
}

const VERSIONS = ["public", "private"].map((visibility, index) => ({
  ...{ id: id(170 + index), url: `${FILES}0`, visibility, bytes: 3_100_000, content_type: "image/jpeg" },
  ...{ width: 1200, height: 800, uploaded_at: "2026-10-04T22:40:00Z", uploaded_by: "Second Owner" },
  ...{ replaced_at: "2026-10-05T22:40:00Z", replaced_by: index ? null : "Your Name", erase_at: inDays(21 - index) },
}));

function media(at, more, search, empty, later) {
  if (at === "folders") return tree(empty);
  if (!at) {
    const kinds = search.get("kinds")?.split(",");
    const q = (search.get("q") ?? "").toLowerCase();
    const trash = search.get("trash") === "true";
    const [folder, tag, visibility] = ["folder", "tag", "visibility"].map((name) => search.get(name));
    const found = MEDIA.filter(
      (file) =>
        (trash ? file.deleted_at : isUsable(file)) &&
        (!kinds || kinds.includes(file.kind)) &&
        (!folder || file.folder === folder) &&
        (search.get("unfiled") !== "true" || !file.folder) &&
        (!tag || file.tags.includes(tag)) &&
        (!visibility || file.visibility === visibility) &&
        file.name.toLowerCase().includes(q),
    );
    const none = empty || search.has("after");
    const filtered = kinds || q || folder || trash || tag;
    const most_bytes = empty ? null : 104_857_600;
    return [200, { media: none ? [] : found, more: !none && !filtered, most_bytes, scans: !empty }];
  }
  const file = MEDIA.find(({ id }) => id === at);
  if (!file) return problem(404, "not_found");
  const used = file === MEDIA[0];
  if (more === "uses") {
    const live_in = used ? ["production", "development"] : [];
    return [200, { entries: used ? [ENTRIES[0]] : [], more: false, live_in, is_share_picture: used }];
  }
  if (more === "versions") return [200, { versions: used ? VERSIONS : [] }];
  if (more === "activity") {
    const events = ["media.replaced", "media.made_public", "media.uploaded", "from.the.future"].map((action) => ({
      ...{ action, who: "Your Name", at: "2026-10-05T22:40:00Z" },
    }));
    return [200, { events: used ? events : [] }];
  }
  return [200, later ? { ...file, revision: 2, tags: ["boats", ...file.tags] } : file];
}

/**
 * `rest` is what follows the project in the address. `manages` is whether this person may change types, and `later` is
 * after somebody else changed the files. Returns nothing for other parts of a project.
 */
export function content(rest, empty, { manages, later }) {
  const { pathname, searchParams } = new URL(rest, "http://studio");
  const [, part, at, more, last] = pathname.split("/");
  if (part === "field-kinds") return [200, KINDS];
  if (part === "types") return types(at, more, last, { empty, manages, search: searchParams });
  if (part === "plans") return [200, { plans: empty ? [] : PLANS }];
  if (part === "languages") return [200, { languages: empty ? [{ ...LANGUAGES[0], entries: 0 }] : LANGUAGES }];
  if (part === "releases") return releases(at, searchParams, empty);
  if (part === "media") return media(at, more, searchParams, empty, later);
  if (part !== "entries") return undefined;
  if (!at) {
    if (
      !["draft", "changed", "live", null].includes(searchParams.get("state")) ||
      searchParams.get("after") === "xyz"
    ) {
      return [422, { error: { code: "invalid_fields", request_id: "test-request" } }];
    }
    const ids = searchParams.get("ids")?.split(",");
    const deleted = searchParams.get("deleted") === "true";
    const found = ENTRIES.filter(
      (entry) =>
        Boolean(entry.deleted_at) === deleted &&
        (!ids || ids.includes(entry.id)) &&
        (!searchParams.get("type") || searchParams.get("type").split(",").includes(entry.type)) &&
        (!searchParams.get("state") || searchParams.get("state") === entry.state) &&
        (searchParams.get("review_asked") !== "true" || entry.review_asked) &&
        (entry.title ?? "").toLowerCase().includes((searchParams.get("q") ?? "").toLowerCase()),
    );
    return [
      200,
      {
        entries: empty || searchParams.has("after") ? [] : found,
        more: !ids && !deleted && found.length > 0 && !empty,
      },
    ];
  }
  const entry = ENTRIES.find(({ id }) => id === at);
  if (!entry) return problem(404, "not_found");
  const story = entry === ENTRIES[0];
  const german = searchParams.get("language") === "de";
  const newest = story ? (german ? 1 : 3) : 1;
  switch (more) {
    case undefined: {
      const { changed_at, changed_by, title } = entry;
      const version = (language) => ({
        language,
        number: language === "en" ? newest : 1,
        title,
        changed_at,
        changed_by,
        yours: changed_by === "Your Name",
      });
      const reviews = entry.review_asked ? [REVIEW] : [];
      const planned = PLANS.filter((plan) => plan.entry === entry.id);
      return [200, { ...entry, versions: entry.languages.map(version), reviews, planned }];
    }
    case "uses":
      return [200, { entries: story ? [ENTRIES[2], ENTRIES[3]] : [], more: false }];
    case "versions": {
      const numbers = Array.from({ length: newest }, (_, index) => newest - index);
      const versions = numbers.map((number) => ({ number, saved_at: "2026-10-05T22:40:00Z", saved_by: "Your Name" }));
      return [200, { versions, more: story && !german }];
    }
    case "document": {
      const language = searchParams.get("language");
      if (!LANGUAGES.some(({ code }) => code === language)) return problem(404, "not_found");
      // The entry without a title stands for one that was written before blocks.
      const form = { language, type_version: 2, earlier_texts: !entry.title, kept: [] };
      if (entry.title === LONG) {
        const kept = [{ path: "price", value: "12.505", problem: "too_many_places", expected: 2 }];
        return [200, { ...form, kept, number: 1, document: { title: LONG } }];
      }
      if (!entry.languages.includes(language)) return [200, { ...form, number: 0, document: {} }];
      const number = Number(searchParams.get("number") ?? newest);
      if (number > newest || !number) return problem(404, "not_found");
      const own = story ? (german ? { title: "Eine Geschichte" } : number === 1 ? FIRST : NEWEST) : {};
      return [200, { ...form, number, document: entry.title && !story ? { title: entry.title } : own }];
    }
  }
  return problem(404, "not_found");
}
