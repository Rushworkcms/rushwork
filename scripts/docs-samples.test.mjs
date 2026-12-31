// Runs the code that the documentation tells people to copy.
import assert from "node:assert/strict";
import { createHmac, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import typescript from "typescript";

const require = createRequire(import.meta.url);
const { createElement } = require("react");
const { renderToStaticMarkup } = require("react-dom/server");

function codeOf(page, title) {
  const text = readFileSync(new URL(`../content/docs/${page}.mdx`, import.meta.url), "utf8");
  const start = text.indexOf(`title="${title}"\n`);
  assert.notEqual(start, -1, `${page} has no sample "${title}"`);
  return text.slice(text.indexOf("\n", start) + 1, text.indexOf("\n```", start));
}

/** The sample with this title, as a module. `stand` replaces what it imports, and `globals` what it finds around it. */
function sample(page, title, stand = {}, globals = {}) {
  const code = codeOf(page, title);
  const { module, jsx, target } = { module: "CommonJS", jsx: "ReactJSX", target: "ESNext" };
  const { outputText } = typescript.transpileModule(code, {
    compilerOptions: {
      module: typescript.ModuleKind[module],
      jsx: typescript.JsxEmit[jsx],
      target: typescript.ScriptTarget[target],
    },
  });
  const exports = {};
  const names = Object.keys(globals);
  new Function("exports", "require", ...names, outputText)(
    exports,
    (name) => stand[name] ?? require(name),
    ...names.map((name) => globals[name]),
  );
  return exports;
}

test("a webhook is believed only with a right and fresh signature", async () => {
  const [bytes, old] = [randomBytes(32), randomBytes(32)];
  process.env.RUSHWORK_WEBHOOK_SECRET = `whsec_${bytes.toString("base64")}`;
  const cleared = [];
  const { POST } = sample("build/webhooks", "app/api/rushwork/route.js", {
    "next/cache": { revalidateTag: (...given) => cleared.push(given) },
  });
  const sign = (key, id, time, body) =>
    `v1,${createHmac("sha256", key).update(`${id}.${time}.${body}`).digest("base64")}`;
  const body = JSON.stringify({ type: "entry.published", data: {} });
  const now = Math.floor(Date.now() / 1000);
  const ask = async (signature, { time = now, sent = body, id = "one" } = {}) => {
    const headers = { "webhook-id": id, "webhook-timestamp": String(time), "webhook-signature": signature };
    return (await POST(new Request("https://www.example.com/", { method: "POST", body: sent, headers }))).status;
  };
  assert.equal(await ask(sign(bytes, "one", now, body)), 204);
  assert.deepEqual(cleared, [["rushwork", { expire: 0 }]]);
  assert.equal(await ask(`${sign(old, "one", now, body)} ${sign(bytes, "one", now, body)}`), 204, "a renewed secret");
  assert.equal(await ask(sign(old, "one", now, body)), 401, "another secret");
  assert.equal(await ask(sign(bytes, "one", now, body), { sent: `${body} ` }), 401, "another body");
  assert.equal(await ask(sign(bytes, "one", now, body), { id: "two" }), 401, "another message");
  assert.equal(await ask(sign(bytes, "one", now - 301, body), { time: now - 301 }), 401, "an old message");
  assert.equal(await ask(sign(bytes, "one", "x", body), { time: "x" }), 401, "no time");
  for (const signature of ["", "v1,", "v1", " "]) assert.equal(await ask(signature), 401, `"${signature}"`);
  assert.equal(cleared.length, 2);
});

test("an app writes and publishes", async () => {
  const asked = [];
  const answers = [Response.json({ id: "new" }, { status: 201 }), Response.json({})];
  const fetch = async (url, { method, headers, body }) => {
    asked.push([method, url.split("/projects/")[1], JSON.parse(body)]);
    assert.match(headers.Authorization, /^Bearer /);
    return answers.shift() ?? Response.json({ error: { code: "key_invalid", message: "No." } }, { status: 401 });
  };
  const { importArticle, rushwork } = sample("build/apps", "import.js", {}, { fetch });
  assert.equal(await importArticle("Hello", "hello"), "new");
  assert.deepEqual(asked[0], [
    "POST",
    "north-site-7k2m/entries",
    { type: "article", document: { title: "Hello", address: "hello" } },
  ]);
  assert.equal(asked[1][1], "north-site-7k2m/entries/new/publish");
  await assert.rejects(rushwork("GET", "/entries", {}), /key_invalid/);
});

test("content is read with the key, and nothing is null", async () => {
  const answers = { "content/article": [200, { entries: [] }], "content/none": [404, {}], "content/bad": [500, {}] };
  const fetch = async (url, { headers }) => {
    assert.match(headers.Authorization, /^Bearer /);
    const [status, body] = answers[url.split("/delivery/v1/")[1]];
    return Response.json(body, { status });
  };
  const { rushwork } = sample("build/fetch-content", "lib/rushwork.js", { "server-only": {} }, { fetch });
  assert.deepEqual(await rushwork("content/article"), { entries: [] });
  assert.equal(await rushwork("content/none"), null);
  await assert.rejects(rushwork("content/bad"), /500/);
});

test("rich text shows every block, and a script stays text", () => {
  const { RichText } = sample("build/fetch-content", "components/rich-text.jsx", {
    "@/components/picture": { Picture: ({ media }) => createElement("i", null, media.url) },
  });
  const text = (text, marks) => [{ text, ...marks }];
  const item = (words, more) => ({ content: text(words), items: [], ...more });
  const blocks = [
    ["header", { level: 2, text: text("Title") }],
    ["paragraph", { text: [...text("both", { bold: true, link: "/map" }), ...text("<script>", { italic: true })] }],
    ["paragraph", { text: [...text("x", { strike: true }), ...text("y", { code: true })] }],
    ["list", { style: "ordered", meta: { start: 3 }, items: [item("Three", { items: [item("Inside")] })] }],
    ["list", { style: "checklist", items: [item("Done", { meta: { checked: true } }), item("Open")] }],
    ["quote", { text: text("Quote"), caption: text("Someone") }],
    ["image", { file: { url: "/boat.jpg" }, caption: [] }],
    ["table", { withHeadings: true, content: [[text("Day")], [text("Monday")]] }],
    ["code", { code: "1 < 2", language: "js" }],
    ["delimiter", {}],
    ["unknown", {}],
  ].map(([type, data], index) => ({ id: String(index), type, data }));
  assert.equal(
    renderToStaticMarkup(createElement(RichText, { value: { blocks } })),
    '<h2>Title</h2><p><a href="/map"><strong>both</strong></a><em>&lt;script&gt;</em></p><p><s>x</s><code>y</code></p>' +
      '<ol start="3"><li>Three<ol><li>Inside</li></ol></li></ol>' +
      '<ul><li><input type="checkbox" disabled="" checked=""/>Done</li><li><input type="checkbox" disabled=""/>Open</li></ul>' +
      "<figure><blockquote>Quote</blockquote><figcaption>Someone</figcaption></figure>" +
      "<figure><i>/boat.jpg</i></figure>" +
      "<table><tbody><tr><th>Day</th></tr><tr><td>Monday</td></tr></tbody></table>" +
      "<pre><code>1 &lt; 2</code></pre><hr/>",
  );
});

test("a picture offers its sizes", () => {
  const { Picture } = sample("build/fetch-content", "components/picture.jsx");
  const media = { url: "/big", width: 800, height: 400, sizes: [{ url: "/small", width: 320 }], description: "Boats" };
  const shown = renderToStaticMarkup(createElement(Picture, { media }));
  assert.match(shown, /srcSet="\/small 320w"/);
  assert.match(shown, /alt="Boats"/);
  assert.doesNotMatch(renderToStaticMarkup(createElement(Picture, { media: { ...media, sizes: [] } })), /srcSet/);
});

test("the preview listens to the Studio and to nobody else", async () => {
  const [posted, asked, shown] = [[], [], []];
  let listener;
  const window = {
    addEventListener: (_, given) => (listener = given),
    parent: { postMessage: (...given) => posted.push(given) },
  };
  const fetch = async (url, { headers }) => {
    asked.push([url, headers.Authorization]);
    return Response.json({ type: "article" });
  };
  const react = { useState: () => [null, (entry) => shown.push(entry)], useEffect: (run) => run() };
  const stand = { react, "@/components/article": { Article: () => null } };
  sample("build/preview", "app/preview/page.jsx", stand, { window, fetch }).default();
  assert.deepEqual(posted, [[{ type: "rushwork:ready" }, "https://cms.example.com"]]);
  const data = { type: "rushwork:preview", token: "t", entry: { id: "1", type: "article", language: "en" } };
  await listener({ origin: "https://evil.example.com", data });
  await listener({ origin: "https://cms.example.com", data: { type: "other" } });
  assert.equal(asked.length, 0);
  await listener({ origin: "https://cms.example.com", data });
  assert.deepEqual(asked, [
    ["https://cms.example.com/delivery/v1/content/article/1?language=en&include=1", "Bearer t"],
  ]);
  assert.deepEqual(shown, [{ type: "article" }]);
});

test("the first website lists articles and shows one, also without its empty fields", async () => {
  assert.equal(codeOf("start/first-website", "lib/rushwork.js"), codeOf("build/fetch-content", "lib/rushwork.js"));
  const article = { id: "1", slug: "boats", content: { title: "Boats", summary: "Two of them" } };
  const rushwork = async (path) =>
    ({ "content/article?per_page=20": { entries: [article] }, "content/article/boats": article })[path] ?? null;
  const { Article } = sample("start/first-website", "components/article.jsx", {
    "@/components/picture": { Picture: () => "picture" },
    "@/components/rich-text": { RichText: () => "body" },
  });
  const stand = {
    "@/lib/rushwork": { rushwork },
    "@/components/article": { Article },
    "next/link": { __esModule: true, default: (props) => createElement("a", props) },
    "next/navigation": {
      notFound: () => {
        throw new Error("not found");
      },
    },
  };
  const list = sample("start/first-website", "app/articles/page.jsx", stand).default;
  assert.match(renderToStaticMarkup(await list()), /<li><a href="\/articles\/boats">Boats<\/a><\/li>/);
  const one = sample("start/first-website", "app/articles/[slug]/page.jsx", stand).default;
  const shown = async (slug) => renderToStaticMarkup(await one({ params: Promise.resolve({ slug }) }));
  assert.equal(await shown("boats"), "<article><h1>Boats</h1><p>Two of them</p></article>");
  await assert.rejects(shown("none"), /not found/);
});

test("an import waits when it is too fast, and says which value does not fit", async () => {
  const waited = [];
  const answers = [
    Response.json({ error: { code: "too_many", message: "Wait.", retry_after_seconds: 7 } }, { status: 429 }),
    Response.json({ id: "new" }, { status: 201 }),
    new Response(null, { status: 204 }),
    Response.json(
      { error: { code: "invalid_content", message: "No.", problems: [{ path: "title", problem: "too_long" }] } },
      { status: 422 },
    ),
  ];
  const setTimeout = (run, time) => (waited.push(time), run());
  const { rushwork } = sample("build/import", "rushwork.js", {}, { fetch: async () => answers.shift(), setTimeout });
  assert.deepEqual(await rushwork("POST", "/entries", {}), { id: "new" });
  assert.deepEqual(waited, [7000]);
  assert.equal(await rushwork("DELETE", "/entries/new"), null);
  await assert.rejects(rushwork("POST", "/entries", {}), /title: too_long/);
});

test("an upload sends the file without a token and waits for the check", async () => {
  const asked = [];
  const answers = [{ id: "m", url: "https://storage/one" }, { state: "checking" }, { state: "ready" }];
  const rushwork = async (...given) => (asked.push(given), answers.shift());
  const fetch = async (url, given) => {
    assert.equal(url, "https://storage/one");
    assert.deepEqual(Object.keys(given), ["method", "body"]);
    return new Response(null, { status: 200 });
  };
  const stand = { "./rushwork.js": { rushwork }, "node:fs/promises": { readFile: async () => Buffer.from("boat") } };
  const { upload } = sample("build/import", "upload.js", stand, { fetch, setTimeout: (run) => run() });
  assert.equal(await upload("pictures/boat.jpg"), "m");
  assert.deepEqual(asked[0], ["POST", "/media", { name: "boat.jpg", bytes: 4 }]);
  answers.push({ id: "m", url: "https://storage/one" }, { state: "refused", problem: "unknown_kind" });
  await assert.rejects(upload("a.svg"), /unknown_kind/);
});

test("the browser example writes titles as text", async () => {
  const fetch = async (url, { headers }) => {
    assert.match(headers.Authorization, /^Bearer rw_pub_/);
    return Response.json({ entries: [{ content: { title: "<b>Boats</b>" } }] });
  };
  const { showArticles } = sample(
    "build/other-programs",
    "articles.js",
    {},
    { fetch, document: { createElement: () => ({}) } },
  );
  const items = [];
  await showArticles({ append: (item) => items.push(item) });
  assert.deepEqual(items, [{ textContent: "<b>Boats</b>" }]);
});

test("the search shows words and no markdown", async () => {
  const { plainWords } = await import("../src/lib/docs-words.js");
  assert.equal(plainWords("| Status | Code |\n| --- | --- |\n| 409 | `in_use` or `a\\|b` |"), "409, in_use or a|b");
  assert.equal(plainWords("Choose **Publish**, see [Plans](/docs/write/plan)."), "Choose Publish, see Plans.");
});
