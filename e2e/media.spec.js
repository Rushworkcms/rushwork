import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const NEW = "/projects/new-project-g7h8";
const VIEWER = "/projects/second-project-a1b2";
const STORAGE = "http://127.0.0.1:8100/rushwork-uploads/one?X-Amz-Signature=abc";

const PAGES = {
  [`${SITE}/media`]: "Media",
  [`${SITE}/media?q=nothing-like-this`]: "Media",
  [`${NEW}/media`]: "Media",
  [`${VIEWER}/media`]: "Media",
  [`${SITE}/media/${id(140)}`]: "Harbour.jpg",
  [`${SITE}/media/${id(141)}`]: /^Maximiliane/,
  [`${SITE}/media/${id(142)}`]: "Film.mp4",
  [`${SITE}/media/${id(143)}`]: "Voice.mp3",
  [`${SITE}/media/${id(144)}`]: "Prices.pdf",
  [`${SITE}/media/${id(145)}`]: "drawing.svg",
  [`${SITE}/media/${id(146)}`]: "Waiting.jpg",
  [`${VIEWER}/media/${id(140)}`]: "Harbour.jpg",
  [`${SITE}/media/${id(140)}?tab=usage`]: "Harbour.jpg",
  [`${SITE}/media/${id(140)}?tab=activity`]: "Harbour.jpg",
  [`${SITE}/media/${id(148)}`]: "Invoice.zip",
  [`${SITE}/media/folders/${id(161)}`]: "Harbour",
  [`${SITE}/media/folders/${id(163)}`]: "Press",
  [`${SITE}/media/trash`]: "Trash",
  [`${NEW}/media/trash`]: "Trash",
};

for (const [path, title] of Object.entries(PAGES)) {
  test(`${path} is accessible, fits and has no errors`, async ({ page }) => {
    const problems = watchForProblems(page);
    await signInAs(page, "owner");
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    await expectNothingCutOff(page, path);
    for (const theme of ["dark", "light"]) {
      await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
      await expectNoProblems(page, `${path} ${theme}`);
    }
    expect(problems).toEqual([]);
  });
}

const FILE = {
  ...{
    id: id(150),
    name: "New.jpg",
    state: "ready",
    kind: "image",
    bytes: 5,
    sizes: [],
    descriptions: {},
    captions: {},
  },
  ...{ visibility: "private", tags: [], note: "", folder: null, revision: 2, uploaded_at: "2026-10-05T22:40:00Z" },
};
const HERE = `${SITE}/media/${id(150)}`;
const START = { [`POST ${SITE}/media`]: [201, { id: id(150), url: STORAGE }] };
const CHECKED = {
  [`POST ${HERE}/uploaded`]: [200, { ...FILE, state: "checking" }],
  [`GET ${HERE}`]: [
    [200, { ...FILE, state: "checking" }],
    [200, FILE],
  ],
};
const picture = { name: "New.jpg", mimeType: "image/jpeg", buffer: Buffer.from("hello") };

/** Stands in for the storage. Returns what arrived. */
async function storage(page, status = 200) {
  const arrived = [];
  await page.route("http://127.0.0.1:8100/rushwork-uploads/**", async (route) => {
    const request = route.request();
    const headers = { "access-control-allow-origin": "http://127.0.0.1:3100", "access-control-allow-methods": "PUT" };
    if (request.method() === "PUT") arrived.push({ body: request.postData(), headers: await request.allHeaders() });
    await route.fulfill({ status: request.method() === "PUT" ? status : 204, headers });
  });
  return arrived;
}

async function choose(page, button, files) {
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), button.click()]);
  await chooser.setFiles(files);
}

test("a file goes straight to the storage, without cookies", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...START, ...CHECKED });
  const arrived = await storage(page);
  await page.goto(`${SITE}/media`);
  await choose(page, page.getByRole("button", { name: "Upload files" }), picture);
  await expect(page.getByText("Checking the file...")).toBeVisible();
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
  await expect(page.getByRole("list", { name: "Uploads" })).toHaveCount(0);
  expect(sent[0].body).toEqual({ name: "New.jpg", bytes: 5 });
  expect(arrived).toHaveLength(1);
  expect(arrived[0].body).toBe("hello");
  expect(arrived[0].headers["x-csrf-token"]).toBeUndefined();
  expect(arrived[0].headers["content-type"]).toBeUndefined();
  expect(problems).toEqual([]);
});

test("each problem of an upload is said in words", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, {
    ...START,
    [`POST ${HERE}/uploaded`]: [200, { ...FILE, state: "refused", problem: "unknown_kind" }],
  });
  await storage(page);
  await page.goto(`${SITE}/media`);
  const button = page.getByRole("button", { name: "Upload files" });
  await choose(page, button, picture);
  await expect(page.getByRole("alert").filter({ hasText: "does not take this kind of file" })).toBeVisible();
  await page.getByRole("button", { name: "Remove New.jpg" }).click();
  await expect(page.getByRole("list", { name: "Uploads" })).toHaveCount(0);
  await choose(page, button, { ...picture, buffer: Buffer.alloc(0) });
  await expect(page.getByText("This file is empty.")).toBeVisible();
  await page.unroute("http://127.0.0.1:8100/rushwork-uploads/**");
  await storage(page, 403);
  await choose(page, button, picture);
  await expect(page.getByText("The storage did not take the file. Try again.")).toBeVisible();
});

test("files can be dropped on the page", async ({ page, isMobile }) => {
  test.skip(isMobile, "Phones have no files to drag.");
  await signInAs(page, "owner");
  await answerApi(page, { ...START, ...CHECKED });
  await storage(page);
  await page.goto(`${SITE}/media`);
  const data = await page.evaluateHandle(() => {
    const data = new DataTransfer();
    data.items.add(new File(["hello"], "New.jpg"));
    return data;
  });
  const list = page.getByRole("list", { name: "Files" });
  // Before the page is ready it does not hear the event.
  await expect(async () => {
    await list.dispatchEvent("dragover", { dataTransfer: data });
    await expect(page.getByText("Let go to upload.")).toBeVisible({ timeout: 500 });
  }).toPass();
  await list.dispatchEvent("drop", { dataTransfer: data });
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
});

test("an upload is cancelled or tried again", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...START, ...CHECKED, [`DELETE ${HERE}`]: [204] });
  await page.route("http://127.0.0.1:8100/rushwork-uploads/**", () => {});
  await page.goto(`${SITE}/media`);
  const button = page.getByRole("button", { name: "Upload files" });
  await choose(page, button, picture);
  await expect(page.getByRole("progressbar", { name: "Upload of New.jpg" })).toBeVisible();
  await page.getByRole("button", { name: "Cancel New.jpg" }).click();
  await expect(page.getByRole("list", { name: "Uploads" })).toHaveCount(0);
  await expect.poll(() => sent.map(({ path }) => path)).toContain(HERE);

  await page.unroute("http://127.0.0.1:8100/rushwork-uploads/**");
  await storage(page, 403);
  await choose(page, button, picture);
  await expect(page.getByRole("alert").filter({ hasText: "The storage did not take the file" })).toBeVisible();
  await page.unroute("http://127.0.0.1:8100/rushwork-uploads/**");
  await storage(page);
  await page.getByRole("button", { name: "Try again: New.jpg" }).click();
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
});

test("a large file goes in parts, and a lost part is sent again", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...CHECKED,
    [`POST ${SITE}/media`]: [201, { id: id(150), url: null, parts: { count: 3, bytes: 4 } }],
    [`POST ${HERE}/parts`]: [200, { url: STORAGE }],
  });
  const arrived = [];
  let lost = false;
  await page.route("http://127.0.0.1:8100/rushwork-uploads/**", async (route) => {
    const headers = { "access-control-allow-origin": "http://127.0.0.1:3100", "access-control-allow-methods": "PUT" };
    const body = route.request().postData();
    if (body === "efgh" && !lost) {
      lost = true;
      return route.fulfill({ status: 503, headers });
    }
    if (body) arrived.push(body);
    await route.fulfill({ status: body ? 200 : 204, headers });
  });
  await page.goto(`${SITE}/media`);
  const large = { ...picture, buffer: Buffer.from("abcdefghij") };
  await choose(page, page.getByRole("button", { name: "Upload files" }), large);
  // It waits for a moment before it sends the part again.
  await expect(page.getByText("The file is uploaded.")).toBeVisible({ timeout: 20_000 });
  expect(arrived.sort()).toEqual(["abcd", "efgh", "ij"]);
  const parts = sent.filter(({ path }) => path === `${HERE}/parts`).map(({ body }) => body.number);
  expect(parts.sort()).toEqual([1, 2, 2, 3]);
});

test("a server that is away for a moment costs no part of a large file", async ({ page }) => {
  await signInAs(page, "owner");
  const parts = `POST ${HERE}/parts`;
  const away = [503, { code: "unavailable" }];
  const answers = {
    ...CHECKED,
    [`POST ${SITE}/media`]: [201, { id: id(150), url: null, parts: { count: 2, bytes: 4 } }],
    [parts]: [[200, { url: STORAGE }], away],
    [`DELETE ${HERE}`]: [204],
  };
  const sent = await answerApi(page, answers);
  const arrived = await storage(page);
  await page.goto(`${SITE}/media`);
  const large = { ...picture, buffer: Buffer.from("abcdefgh") };
  await choose(page, page.getByRole("button", { name: "Upload files" }), large);
  const problem = page.getByRole("alert").filter({ hasText: "The connection broke after 50%." });
  await expect(problem).toBeVisible({ timeout: 20_000 });
  expect(arrived).toHaveLength(1);
  answers[parts] = [200, { url: STORAGE }];
  await page.getByRole("button", { name: "Try again: New.jpg" }).click();
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
  expect(arrived.map(({ body }) => body).sort()).toEqual(["abcd", "efgh"]);
  expect(sent.filter(({ path }) => path === `${SITE}/media`)).toHaveLength(1);
});

test("a file that arrived is not sent again after a lost answer", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...START, ...CHECKED, [`POST ${HERE}/uploaded`]: [[0], [200, FILE]] });
  const arrived = await storage(page);
  await page.goto(`${SITE}/media`);
  await choose(page, page.getByRole("button", { name: "Upload files" }), picture);
  await page.getByRole("button", { name: "Try again: New.jpg" }).click();
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
  expect(arrived).toHaveLength(1);
  expect(sent.filter(({ path }) => path === `${SITE}/media`)).toHaveLength(1);
});

const HARBOUR = `${SITE}/media/${id(140)}`;

test("the texts of a file are written for each language", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`PATCH ${HARBOUR}`]: [
      [409, { code: "changed_meanwhile" }],
      [200, { ...FILE, tags: ["boats", "night"] }],
    ],
  });
  await page.goto(HARBOUR);
  await expect(page.getByRole("img", { name: "Boats at night" })).toBeVisible();
  await page.getByLabel("Language of the texts").selectOption("de");
  await page.getByLabel(/^What it shows, in German/).fill("Boote bei Nacht");
  await page.getByRole("button", { name: "Remove the tag summer" }).click();
  await page.getByRole("combobox", { name: /^Tags/ }).fill("Boats");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("list", { name: "Tags of this file" })).toContainText("boats");
  const save = page.getByRole("button", { name: "Save", exact: true });
  await save.click();
  await expect(page.getByRole("alert").filter({ hasText: /Someone else saved this/ })).toBeVisible();
  await expect(page.getByLabel(/^What it shows, in German/)).toHaveValue("Boote bei Nacht");
  await save.click();
  // Beside the button, because the title can be far out of sight.
  await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeInViewport();
  await page.getByLabel(/^What it shows, in German/).fill("Boote");
  await expect(page.getByText("Saved.")).toHaveCount(0);
  expect(sent[1].body).toEqual({
    ...{ name: "Harbour.jpg", note: "", tags: ["night", "boats"], revision: 1 },
    descriptions: { en: "Boats at night", de: "Boote bei Nacht", "pt-BR": "" },
    captions: { en: "", de: "", "pt-BR": "" },
  });
});

test("texts never go over what somebody else changed meanwhile", async ({ page, isMobile }) => {
  test.skip(isMobile, "Only a wide screen shows a file beside the others.");
  await signInAs(page, "owner", "wide");
  await page.setViewportSize({ width: 1728, height: 900 });
  const bulk = `POST ${SITE}/media/bulk`;
  const sent = await answerApi(page, {
    [bulk]: [200, { done: [id(143)], refused: [] }],
    [`PATCH ${HARBOUR}`]: [409, { code: "changed_meanwhile" }],
  });
  const tags = page.getByRole("list", { name: "Tags of this file" });
  const name = page.getByLabel("Name", { exact: true });
  const move = async () => {
    await page.getByRole("checkbox", { name: "Choose Voice.mp3" }).check();
    const bar = page.getByRole("region", { name: "Chosen files" });
    await bar.getByRole("button", { name: "Move", exact: true }).click();
    await bar.getByRole("button", { name: "Move", exact: true }).click();
    await expect(page.getByText("1 file is in no folder now.")).toBeVisible();
  };
  const open = async () => {
    await page.goto(`${SITE}/media`);
    await page.getByRole("link", { name: /^Harbour.jpg/ }).click();
    await expect(tags).toContainText("night");
    await expect(tags).not.toContainText("boats");
  };

  // Nothing is typed yet, so the fields show what is there now.
  await open();
  await signInAs(page, "editor");
  await move();
  await expect(tags).toContainText("boats");

  // Something is typed. It stays, and the server can tell that it is about the older file.
  await signInAs(page, "owner");
  await open();
  await name.fill("Port.jpg");
  await signInAs(page, "editor");
  const renewed = page.waitForResponse((answer) => answer.url().includes("_rsc") && answer.url().includes(id(140)));
  await move();
  await renewed;
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("alert").filter({ hasText: /Someone else saved this/ })).toBeVisible();
  await expect(name).toHaveValue("Port.jpg");
  expect(sent.at(-1).body).toMatchObject({ name: "Port.jpg", revision: 1, tags: ["night", "summer"] });
});

async function more(page, name, action) {
  await page.getByRole("button", { name: `More for ${name}` }).click();
  await page.getByRole("menuitem", { name: action, exact: true }).click();
}

test("only a file that nothing shows goes to the trash", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/media/${id(144)}`;
  await answerApi(page, { [`DELETE ${path}`]: [[409, { code: "in_use" }], [204]] });
  await page.goto(path);
  await more(page, "Prices.pdf", "Move to trash");
  const question = page.getByRole("group", { name: "Move Prices.pdf to the trash?" });
  await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
  await question.getByRole("button", { name: "Move to trash" }).click();
  await expect(question.getByRole("alert")).toContainText("Entries show it.");
  await question.getByRole("button", { name: "Move to trash" }).click();
  await expect(page).toHaveURL(`${SITE}/media`);
  await expect(page.getByText("Prices.pdf is in the trash.")).toBeVisible();
});

test("a file becomes public, private, and gets new content", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...START,
    ...CHECKED,
    [`POST ${HARBOUR}/visibility`]: [
      [409, { code: "is_live" }],
      [200, FILE],
    ],
    [`POST ${HARBOUR}/replace`]: [200, FILE],
  });
  await storage(page);
  await page.goto(HARBOUR);
  await expect(page.getByRole("button", { name: "Copy address" })).toBeVisible();
  await more(page, "Harbour.jpg", "Make private");
  const question = page.getByRole("group", { name: "Make this file private?" });
  await question.getByRole("button", { name: "Make private" }).click();
  await expect(question.getByRole("alert")).toContainText("A website shows it now.");
  await question.getByRole("button", { name: "Make private" }).click();
  await expect(page.getByText("The file is private.")).toBeVisible();
  await more(page, "Harbour.jpg", "Replace");
  await choose(page, page.getByRole("button", { name: "Choose the new picture" }), picture);
  await expect(page.getByText("The file is replaced.")).toBeVisible();
  expect(sent.find(({ path }) => path === `${SITE}/media`).body.replaces).toBe(id(140));
  expect(sent.at(-1).body).toEqual({ with: id(150) });
  await page.goto(`${SITE}/media/${id(144)}`);
  await expect(page.getByRole("button", { name: "Copy address" })).toHaveCount(0);
});

test("Cancel stops a replacement that is on its way", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...START,
    ...CHECKED,
    [`DELETE ${HERE}`]: [204],
    [`POST ${HARBOUR}/replace`]: [200, FILE],
  });
  let release;
  const held = new Promise((resolve) => {
    release = resolve;
  });
  await page.route("http://127.0.0.1:8100/rushwork-uploads/**", async (route) => {
    await held;
    await route.fulfill({ status: 200, headers: { "access-control-allow-origin": "*" } }).catch(() => {});
  });
  await page.goto(HARBOUR);
  await more(page, "Harbour.jpg", "Replace");
  const panel = page.getByRole("group", { name: "Replace Harbour.jpg" });
  await choose(page, panel.getByRole("button", { name: "Choose the new picture" }), picture);
  await expect(panel.getByRole("progressbar")).toBeVisible();
  await panel.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(panel).toHaveCount(0);
  await expect.poll(() => sent.map(({ path }) => path)).toContain(HERE);
  release();
  await page.waitForTimeout(1500);
  expect(sent.map(({ path }) => path)).toEqual([`${SITE}/media`, HERE]);
});

test("earlier versions come back or go for good", async ({ page }) => {
  await signInAs(page, "owner");
  const versions = `${HARBOUR}/versions`;
  await answerApi(page, {
    [`POST ${versions}/${id(170)}/restore`]: [200, FILE],
    [`DELETE ${versions}/${id(171)}`]: [204],
  });
  await page.goto(`${HARBOUR}?tab=usage`);
  await expect(page.getByRole("link", { name: "The share picture of your websites" })).toBeVisible();
  await page.getByRole("button", { name: "Restore", exact: true }).first().click();
  await page.getByRole("button", { name: "Restore version" }).click();
  await expect(page.getByText("The version is restored.")).toBeVisible();
  await page.getByRole("button", { name: "Erase", exact: true }).last().click();
  await page.getByRole("button", { name: "Erase version" }).click();
  await expect(page.getByText("The version is erased.")).toBeVisible();
});

const showFolders = async (page, isMobile) => {
  if (isMobile) await page.getByRole("button", { name: "Folders", exact: true }).click();
};

test("the folders are walked through with the keyboard", async ({ page, isMobile }) => {
  test.skip(isMobile, "Phones have no arrow keys.");
  await signInAs(page, "owner");
  await page.goto(`${SITE}/media`);
  const item = (name) => page.getByRole("treeitem", { name });
  await expect(item(/^Website/)).toHaveAttribute("aria-expanded", "false");
  await item(/^Website/).focus();
  await page.keyboard.press("ArrowRight");
  await expect(item(/^Website/)).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("ArrowRight");
  await expect(item(/^Harbour/)).toBeFocused();
  await expect(item(/^Harbour/)).toHaveAttribute("aria-level", "2");
  await page.keyboard.press("End");
  await expect(item(/^Press/)).toBeFocused();
  await page.keyboard.press("h");
  await expect(item(/^Harbour/)).toBeFocused();
  await expect(page.locator('[role=tree] [tabindex="0"]')).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(`${SITE}/media/folders/${id(161)}`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Harbour");
  await expect(page.getByRole("navigation", { name: "Folders above" })).toContainText("Website");
});

test("a phone shows the folders in place of the files", async ({ page, isMobile }) => {
  test.skip(!isMobile, "Wide screens show both.");
  await signInAs(page, "owner");
  await page.goto(`${SITE}/media`);
  await showFolders(page, isMobile);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Folders");
  await expect(page.getByRole("list", { name: "Files" })).toBeHidden();
  await page.getByRole("treeitem", { name: /^Press/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Press");
});

test("folders are made, renamed and deleted in place", async ({ page }) => {
  await signInAs(page, "owner");
  const folder = `${SITE}/media/folders/${id(161)}`;
  const sent = await answerApi(page, {
    [`POST ${SITE}/media/folders`]: [
      [422, { code: "invalid_fields", fields: { name: "taken" } }],
      [201, { id: id(164), parent: id(161), name: "Boats", files: 0 }],
    ],
    [`PATCH ${folder}`]: [200, { id: id(161), parent: null, name: "Port", files: 1 }],
    [`DELETE ${folder}`]: [204],
  });
  await page.goto(folder);
  await page.getByRole("button", { name: "New folder" }).click();
  await expect(page.getByLabel("Name", { exact: true })).toBeFocused();
  await page.keyboard.type("Boats");
  await expect(page.getByLabel("Inside of")).toHaveValue(id(161));
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert").filter({ hasText: "has this name already" })).toBeVisible();
  await page.getByRole("button", { name: "Create folder" }).click();
  await expect(page.getByText("The folder Boats is created.")).toBeVisible();
  expect(sent[1].body).toEqual({ name: "Boats", parent: id(161) });

  await more(page, "Harbour", "Rename or move");
  // A folder cannot go into itself or into what is in it.
  await expect(page.getByLabel("Inside of").locator("option")).toHaveCount(3);
  await page.getByLabel("Inside of").selectOption("");
  await page.getByRole("button", { name: "Save folder" }).click();
  await expect(page.getByText("The folder is saved.")).toBeVisible();

  await more(page, "Harbour", "Delete folder");
  const question = page.getByRole("group", { name: "Delete the folder Harbour?" });
  await expect(question).toContainText("moves to Website");
  await question.getByRole("button", { name: "Delete folder" }).click();
  await expect(page).toHaveURL(`${SITE}/media/folders/${id(160)}`);
});

test("several files are chosen and changed together", async ({ page, isMobile }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`POST ${SITE}/media/bulk`]: [
      [200, { done: [id(142), id(143)], refused: [] }],
      [200, { done: [id(144)], refused: [{ id: id(140), problem: "in_use" }] }],
    ],
  });
  await page.goto(`${SITE}/media`);
  const box = (name) => page.getByRole("checkbox", { name: `Choose ${name}` });
  await box("Film.mp4").check();
  await box("Voice.mp3").check();
  const bar = page.getByRole("region", { name: "Chosen files" });
  await expect(bar.getByRole("status")).toHaveText("2 files chosen");
  await expect(bar.getByRole("link", { name: "Download" })).toHaveAttribute(
    "href",
    new RegExp(`/media/zip\\?ids=${id(142)}(,|%2C)${id(143)}$`),
  );
  await bar.getByRole("button", { name: "Move", exact: true }).click();
  await bar.getByLabel("To", { exact: true }).selectOption(id(163));
  await bar.getByRole("button", { name: "Move", exact: true }).click();
  await expect(page.getByText("2 files are moved to Press.")).toBeVisible();
  await expect(bar).toHaveCount(0);
  expect(sent[0].body).toEqual({ action: "move", ids: [id(142), id(143)], folder: id(163) });

  // What was refused stays chosen.
  await box("Harbour.jpg").check();
  if (isMobile) await box("Prices.pdf").check();
  else await box("Prices.pdf").click({ modifiers: ["Shift"] });
  await expect(bar.getByRole("status")).toHaveText(isMobile ? "2 files chosen" : "5 files chosen");
  await bar.getByRole("button", { name: "Move to trash" }).click();
  await bar.getByRole("button", { name: "Move to trash" }).click();
  await expect(
    page.getByText("1 file is in the trash. Harbour.jpg stays, because it is shown by an entry."),
  ).toBeVisible();
  await expect(box("Harbour.jpg")).toBeChecked();
  await expect(bar.getByRole("status")).toHaveText("1 file chosen");
  await page.getByRole("button", { name: "Clear" }).click();
  await expect(bar).toHaveCount(0);
});

test("files are dragged into a folder", async ({ page, isMobile }) => {
  test.skip(isMobile, "Phones use Move in the bar.");
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${SITE}/media/bulk`]: [200, { done: [id(143)], refused: [] }] });
  await page.goto(`${SITE}/media`);
  const file = page.getByRole("list", { name: "Files" }).getByRole("listitem").filter({ hasText: "Voice.mp3" });
  await file.dragTo(page.getByRole("treeitem", { name: /^Press/ }));
  await expect(page.getByText("1 file is moved to Press.")).toBeVisible();
  expect(sent[0].body).toEqual({ action: "move", ids: [id(143)], folder: id(163) });
});

test("the view and the filters are kept", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/media`);
  await page.getByRole("button", { name: "List", exact: true }).click();
  await expect(page.getByRole("table", { name: "Files" })).toBeVisible();
  await expectNothingCutOff(page, "the list of files");
  await expect(page.getByRole("table", { name: "Files" })).toBeVisible();
  const cookies = await page.context().cookies("http://127.0.0.1:3100");
  expect(cookies.find(({ name }) => name === "rushwork_media")?.value).toBe("list");
  await page.getByLabel("Tag", { exact: true }).selectOption("night");
  await expect(page).toHaveURL(/tag=night/);
  await expect(page.getByRole("link", { name: "Harbour.jpg" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Film.mp4" })).toHaveCount(0);
  await page.goto(`${SITE}/media?kinds=toString&sort=constructor`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Media");
});

test("on a wide screen a file opens beside the others", async ({ page, isMobile }) => {
  test.skip(isMobile, "A phone shows one at a time.");
  await signInAs(page, "owner", "wide");
  await page.setViewportSize({ width: 1728, height: 900 });
  await page.goto(`${SITE}/media`);
  await page.getByRole("link", { name: /^Film.mp4/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Film.mp4" })).toBeVisible();
  await expect(page.getByRole("list", { name: "Files" })).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
  await page.getByRole("link", { name: "Close Film.mp4" }).click();
  await expect(page).toHaveURL(`${SITE}/media`);
  await expect(page.getByRole("link", { name: /^Film.mp4/ })).toBeFocused();
});

test("the trash gives files back or erases them", async ({ page }) => {
  await signInAs(page, "owner");
  const file = `${SITE}/media/${id(147)}`;
  const sent = await answerApi(page, {
    [`POST ${file}/restore`]: [200, FILE],
    [`POST ${file}/erase`]: [204],
    [`POST ${SITE}/media/bulk`]: [200, { done: [id(147)], refused: [{ id: id(148), problem: "infected" }] }],
  });
  await page.goto(`${SITE}/media/trash`);
  // A virus never comes back.
  await expect(page.getByRole("button", { name: "Restore Invoice.zip" })).toHaveCount(0);
  await page.getByRole("button", { name: "Restore Old harbour.jpg" }).click();
  await expect(page.getByText(/^Old harbour.jpg is back/)).toBeVisible();
  for (const name of ["Old harbour.jpg", "Invoice.zip"])
    await page.getByRole("checkbox", { name: `Choose ${name}` }).check();
  await page.getByRole("region", { name: "Chosen files" }).getByRole("button", { name: "Restore" }).click();
  await expect(page.getByText("1 file is back. Invoice.zip stays, because it has a virus.")).toBeVisible();
  expect(sent.at(-1).body).toEqual({ action: "restore", ids: [id(147), id(148)] });

  await page.goto(file);
  await page.getByRole("button", { name: "Delete for good: Old harbour.jpg" }).click();
  const question = page.getByRole("group", { name: "Delete Old harbour.jpg for good?" });
  await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
  await question.getByRole("button", { name: "Delete for good" }).click();
  await expect(page.getByText("Old harbour.jpg is erased.")).toBeVisible();
  await expect(page).toHaveURL(`${SITE}/media/trash`);
});

test("a restore that fails says so", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [`POST ${SITE}/media/bulk`]: [0] });
  await page.goto(`${SITE}/media/trash`);
  await page.getByRole("checkbox", { name: "Choose Old harbour.jpg" }).check();
  await page.getByRole("region", { name: "Chosen files" }).getByRole("button", { name: "Restore" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "The server did not answer." })).toBeVisible();
});

test("only who may delete files can erase an earlier version", async ({ page }) => {
  await signInAs(page, "editor");
  await page.goto(`${HARBOUR}?tab=usage`);
  await expect(page.getByRole("button", { name: "Restore", exact: true })).toHaveCount(2);
  await expect(page.getByRole("button", { name: "Erase", exact: true })).toHaveCount(0);
});

test("a viewer looks and changes nothing", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${VIEWER}/media`);
  await expect(page.getByRole("button", { name: "Upload files" })).toHaveCount(0);
  await page.goto(`${VIEWER}/media/${id(144)}`);
  await expect(page.getByRole("link", { name: "Download" })).toBeVisible();
  for (const name of ["Save", /^More for/]) await expect(page.getByRole("button", { name })).toHaveCount(0);
});

test("an entry gets files from the library and from the computer", async ({ page }) => {
  await signInAs(page, "owner");
  const harbour = { ...FILE, id: id(140), name: "Harbour.jpg" };
  const sent = await answerApi(page, {
    ...START,
    ...CHECKED,
    [`GET ${SITE}/media`]: [200, { media: [harbour], more: false, most_bytes: 1000 }],
    [`POST ${SITE}/entries`]: [201, { id: id(121) }],
  });
  await storage(page);
  await page.goto(`${SITE}/content/new?type=article`);
  const field = page.getByRole("group", { name: "Pictures", exact: true });
  const add = field.getByRole("button", { name: "Add file" });
  await add.click();
  await expect(field.getByLabel("Find by name")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(add).toBeFocused();
  await add.click();
  await field.getByRole("button", { name: /^Harbour.jpg/ }).click();
  await expect(field.getByRole("link", { name: "Harbour.jpg" })).toBeVisible();
  await add.click();
  await choose(page, field.getByRole("button", { name: "Upload from this computer" }), picture);
  await expect(field.getByRole("link", { name: "New.jpg" })).toBeVisible();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("The entry is saved as a draft.")).toBeVisible();
  const { document } = sent.find(({ path }) => path === `${SITE}/entries`).body;
  expect(document.pictures).toEqual([id(140), id(150)]);
});

test("a message stays with the page it is about", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/media/${id(144)}`;
  await answerApi(page, { [`POST ${path}/visibility`]: [200, FILE] });
  await page.goto(path);
  await more(page, "Prices.pdf", "Make public");
  await page.getByRole("button", { name: "Make public" }).click();
  const message = page.getByText("The file is public.");
  await expect(message).toBeVisible();
  await more(page, "Prices.pdf", "Move to trash");
  await expect(message).toHaveCount(0);
  await page.getByRole("button", { name: "Cancel" }).click();

  await more(page, "Prices.pdf", "Make public");
  await page.getByRole("button", { name: "Make public" }).click();
  await expect(message).toBeVisible();
  await page.getByRole("navigation", { name: "Parts of Prices.pdf" }).getByRole("link", { name: "Usage" }).click();
  await expect(page).toHaveURL(/tab=usage/);
  await expect(message).toHaveCount(0);
});

test("nothing moves under the pointer", async ({ page, isMobile }) => {
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await signInAs(page, "owner");
  await page.goto(HARBOUR);
  const copy = page.getByRole("button", { name: /^(Copy address|Copied)$/ });
  const before = await copy.boundingBox();
  await copy.click();
  await expect(copy).toHaveText(/Copied/);
  expect(await copy.boundingBox()).toEqual(before);

  await page.goto(`${SITE}/media`);
  await page.getByRole("checkbox", { name: "Choose Film.mp4" }).check();
  const bar = page.getByRole("region", { name: "Chosen files" });
  const clear = bar.getByRole("button", { name: "Clear" });
  const all = bar.getByRole("button", { name: "Choose all on this page" });
  const place = await clear.boundingBox();
  await all.click();
  await expect(all).toHaveAttribute("aria-disabled", "true");
  const after = await clear.boundingBox();
  expect(after.height).toBe(place.height);
  if (!isMobile) expect(after.y).toBe(place.y);
});

test("the details name the place that is shown", async ({ page, isMobile }) => {
  test.skip(isMobile, "A phone shows one at a time.");
  await signInAs(page, "owner", "wide");
  await page.setViewportSize({ width: 1728, height: 900 });
  await page.goto(`${SITE}/media?kinds=video`);
  await expect(page.getByRole("heading", { level: 2, name: "Videos" })).toBeVisible();
  await page.goto(`${SITE}/media?unfiled=true`);
  await expect(page.getByRole("heading", { level: 2, name: "Not in a folder" })).toBeVisible();
  await page.getByRole("checkbox", { name: "Choose Voice.mp3" }).check();
  await expect(page.getByText("Actions for it are below the files.")).toBeVisible();
});

test("a file of the trash opens beside the trash", async ({ page, isMobile }) => {
  test.skip(isMobile, "A phone shows one at a time.");
  await signInAs(page, "owner", "wide");
  await page.setViewportSize({ width: 1728, height: 900 });
  await page.goto(`${SITE}/media/trash`);
  await page.getByRole("link", { name: "Old harbour.jpg" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Old harbour.jpg" })).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Trash");
  await expect(page.getByRole("link", { name: "Invoice.zip" })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Trash/ })).toHaveAttribute("aria-current", "page");
  await page.getByRole("link", { name: "Close Old harbour.jpg" }).click();
  await expect(page).toHaveURL(`${SITE}/media/trash`);
});

test("on a phone a file starts at its top, and the list comes back where it was", async ({ page, isMobile }) => {
  test.skip(!isMobile, "On wide screens the list scrolls by itself.");
  await signInAs(page, "owner");
  await page.goto(`${SITE}/media`);
  const prices = page.getByRole("link", { name: /^Prices.pdf/ });
  await prices.scrollIntoViewIfNeeded();
  await page.evaluate(() => window.scrollTo(0, 300));
  const top = await page.evaluate(() => window.scrollY);
  expect(top).toBeGreaterThan(0);
  await prices.click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Prices.pdf");
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
  await page.getByRole("link", { name: "All files" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Media");
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(top - 60);
});

test("on a phone the filters leave room for the files", async ({ page, isMobile }) => {
  test.skip(!isMobile, "Only a phone is this narrow.");
  await signInAs(page, "owner");
  await page.goto(`${SITE}/media`);
  const y = async (part) => (await part.boundingBox()).y;
  const search = await y(page.getByRole("searchbox"));
  expect(Math.abs((await y(page.getByRole("button", { name: "List", exact: true }))) - search)).toBeLessThan(8);
  expect(await y(page.getByLabel("Tag", { exact: true }))).toBe(await y(page.getByLabel("Kind", { exact: true })));
});
