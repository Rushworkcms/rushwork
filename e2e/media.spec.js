import { expect, test } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, watchForProblems } from "./helpers";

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

const FILE = { id: id(150), name: "New.jpg", state: "ready", kind: "image", bytes: 5, sizes: [], descriptions: {} };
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
  await page.getByRole("button", { name: "Hide New.jpg" }).click();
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
  const table = page.getByRole("table", { name: "Media" });
  // Before the page is ready it does not hear the event.
  await expect(async () => {
    await table.dispatchEvent("dragover", { dataTransfer: data });
    await expect(page.getByText("Let go to upload.")).toBeVisible({ timeout: 500 });
  }).toPass();
  await table.dispatchEvent("drop", { dataTransfer: data });
  await expect(page.getByText("The file is uploaded.")).toBeVisible();
});

test("a description is written for each language", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/media/${id(140)}`;
  const sent = await answerApi(page, { [`PATCH ${path}`]: [200, FILE] });
  await page.goto(path);
  await expect(page.getByRole("img", { name: "Boats at night" })).toBeVisible();
  await page.getByLabel(/What it shows, in German/).fill("Boote bei Nacht");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("Saved.")).toBeVisible();
  expect(sent[0].body).toEqual({
    name: "Harbour.jpg",
    descriptions: { en: "Boats at night", de: "Boote bei Nacht", "pt-BR": "" },
  });
});

test("only a file that nothing shows can be deleted", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/media/${id(144)}`;
  await answerApi(page, { [`DELETE ${path}`]: [[409, { code: "in_use" }], [204]] });
  await page.goto(`${SITE}/media/${id(140)}`);
  await expect(page.getByRole("button", { name: "Delete file" })).toHaveCount(0);
  await page.goto(path);
  await page.getByRole("button", { name: "Delete file" }).click();
  const question = page.getByRole("group", { name: "Delete Prices.pdf?" });
  await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
  await question.getByRole("button", { name: "Delete file" }).click();
  await expect(question.getByRole("alert")).toContainText("Entries show it.");
  await question.getByRole("button", { name: "Delete file" }).click();
  await expect(page).toHaveURL(`${SITE}/media`);
  await expect(page.getByText("Prices.pdf is deleted.")).toBeVisible();
});

test("a viewer looks and changes nothing", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${VIEWER}/media`);
  await expect(page.getByRole("button", { name: "Upload files" })).toHaveCount(0);
  await page.goto(`${VIEWER}/media/${id(144)}`);
  await expect(page.getByRole("link", { name: "Download" })).toBeVisible();
  for (const name of ["Save", "Delete file"]) await expect(page.getByRole("button", { name })).toHaveCount(0);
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
