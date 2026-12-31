import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const NEW = "/projects/new-project-g7h8";
const VIEWER = "/projects/second-project-a1b2";
const STORY = `${SITE}/content/${id(120)}`;

const PAGES = {
  [`${SITE}/content`]: "Content",
  [`${SITE}/content?q=nothing-like-this`]: "Content",
  [`${SITE}/content?deleted=true`]: "Deleted content",
  [`${SITE}/content?state=live`]: "Content",
  [`${NEW}/content`]: "Content",
  [`${VIEWER}/content`]: "Content",
  [`${SITE}/content/new`]: "New entry",
  [`${SITE}/content/new?type=article`]: "New article",
  [STORY]: "A story about weaving",
  [`${STORY}?language=de`]: "A story about weaving",
  [`${SITE}/content/${id(121)}`]: "Without a title",
  [`${SITE}/content/${id(122)}`]: /^Maximiliane/,
  [`${SITE}/content/${id(124)}`]: "A deleted story",
  [`${VIEWER}/content/${id(120)}`]: "A story about weaving",
  [`${STORY}/versions?language=en`]: "Earlier versions",
  [`${STORY}/versions?language=en&number=1`]: "Earlier versions",
  [`${SITE}/types`]: "Content types",
  [`${NEW}/types`]: "No content type yet",
  [`${SITE}/types/new`]: "Create a content type",
  [`${SITE}/types/article`]: "Article",
  [`${SITE}/types/quote`]: "Quote",
  [`${SITE}/types/empty`]: "Empty type",
  [`${SITE}/types/notice`]: "Notice",
  [`${VIEWER}/types/article`]: "Article",
  [`${SITE}/types/article/versions`]: "Article",
  [`${SITE}/types/notice/versions`]: "Notice",
  [`${SITE}/types/empty/versions`]: "Empty type",
  [`${SITE}/types/article/versions/compare?older=1&newer=2`]: "Compare",
  [`${SITE}/types/article/api`]: "Article",
  [`${SITE}/types/article/settings`]: "Article",
  [`${SITE}/types/quote/settings`]: "Quote",
  [`${SITE}/languages`]: "Languages",
  [`${NEW}/languages`]: "Languages",
};

for (const [path, title] of Object.entries(PAGES)) {
  test(`${path} is accessible, fits and has no errors`, async ({ page }) => {
    const problems = watchForProblems(page);
    await signInAs(page, "owner");
    // The titles of referenced entries are read by the browser.
    await page.route("**/api/v1/**/entries?**", (route) => route.fulfill({ json: { entries: [], more: false } }));
    await page.route("**/api/v1/**/media?**", (route) => route.fulfill({ json: { media: [], more: false } }));
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    await expect(page.getByText(/Loading the editor/)).toHaveCount(0);
    await expectNothingCutOff(page, path);
    for (const theme of ["dark", "light"]) {
      await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
      await expectNoProblems(page, `${path} ${theme}`);
    }
    expect(problems).toEqual([]);
  });
}

const DOCUMENT = `POST ${SITE}/entries/${id(120)}/document`;
const ENTRIES = {
  [`GET ${SITE}/entries`]: [200, { entries: [], more: false }],
  [`GET ${SITE}/media`]: [200, { media: [], more: false }],
};
/** The line of the text "Body" that somebody writes in. */
const body = (page) => page.getByRole("group", { name: "Body", exact: true }).getByRole("textbox").first();
const writes = (sent) => sent.filter(({ body }) => body).map(({ body }) => body);

test("a draft is saved with everything that was typed", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...ENTRIES,
    [`POST ${SITE}/entries`]: [201, { id: id(120) }],
  });
  await page.goto(`${SITE}/content/new?type=article`);
  await page.getByLabel("Title").fill("Über uns & more");
  await page.getByRole("button", { name: "Make it from the title" }).click();
  await expect(page.getByLabel("Address")).toHaveValue("uber-uns-more");
  await body(page).click();
  await page.keyboard.type("Plain ");
  await page.keyboard.press("Control+b");
  await expect(body(page)).toBeFocused();
  await page.keyboard.type("bold");
  await page.getByLabel("Featured").check();
  await page.getByLabel("Emphasis").selectOption("Strong");
  await page.getByLabel("News").check();
  await page.getByRole("button", { name: "Add gallery" }).click();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("The entry is saved as a draft.")).toBeVisible();
  await expect(page).toHaveURL(STORY);
  const [{ type, document }] = writes(sent);
  expect(type).toBe("article");
  const { sections, ...rest } = document;
  expect(sections).toEqual([{ _type: "gallery", _key: expect.stringMatching(/^[a-f0-9]{12}$/) }]);
  expect(rest).toEqual({
    title: "Über uns & more",
    address: "uber-uns-more",
    body: {
      blocks: [
        {
          id: expect.any(String),
          type: "paragraph",
          data: { text: [{ text: "Plain " }, { text: "bold", bold: true }] },
        },
      ],
    },
    featured: true,
    emphasis: "strong",
    topics: ["news"],
  });
});

test("a link in a text never runs a script", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await page.goto(`${SITE}/content/new?type=article`);
  await body(page).click();
  await page.keyboard.type("Read");
  await page.keyboard.press("Shift+Home");
  await page.getByRole("button", { name: "Link", exact: true }).click();
  await page.getByLabel("Link to").fill("javascript:alert(1)");
  await page.getByRole("button", { name: "Set link" }).click();
  await expect(page.getByText(/This link does not work/)).toBeVisible();
  await page.getByLabel("Link to").fill("/about");
  await page.keyboard.press("Enter");
  await expect(body(page).locator("a")).toHaveAttribute("href", "/about");
});

test("a problem inside a closed block leads there", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, {
    ...ENTRIES,
    [DOCUMENT]: [
      422,
      {
        code: "invalid_content",
        problems: [
          { path: "sections/b2/quotes/c3/text", problem: "too_long" },
          { path: "address", problem: "taken" },
        ],
      },
    ],
  });
  await page.goto(STORY);
  await page.getByLabel("Title").fill("Changed");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("Nothing was saved. These values need fixing:")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Quote");
  await expect(page.getByLabel("Text")).toBeFocused();
  await page.getByRole("button", { name: "Address", exact: true }).click();
  await expect(page.getByLabel("Address")).toBeFocused();
  await expect(page.getByLabel("Title")).toHaveValue("Changed");
});

test("a newer version is never replaced without a question", async ({ page }) => {
  await signInAs(page, "owner");
  const saved = { language: "en", number: 5, document: { title: "Mine" } };
  const sent = await answerApi(page, {
    ...ENTRIES,
    [DOCUMENT]: [
      [409, { code: "changed_meanwhile" }],
      [200, saved],
    ],
    [`GET ${SITE}/entries/${id(120)}/document`]: [200, { language: "en", number: 4, document: {} }],
  });
  await page.goto(STORY);
  await page.getByLabel("Title").fill("Mine");
  await page.keyboard.press("Control+s");
  const question = page.getByRole("group", { name: /Someone saved a newer version/ });
  await expect(question).toBeVisible();
  await question.getByRole("button", { name: "Save mine as the newest" }).click();
  await expect(page.getByText("Saved as version 5.")).toBeVisible();
  expect(writes(sent).map(({ number }) => number)).toEqual([3, 4]);
});

test("what is not saved is not lost by a click", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await page.goto(STORY);
  await page.getByLabel("Title").fill("Changed");
  await page.getByRole("link", { name: "All of type Article" }).click();
  await expect(page.getByRole("group", { name: "Leave without saving?" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(STORY);
  await expect(page.getByLabel("Title")).toHaveValue("Changed");
  await page.getByRole("link", { name: "All of type Article" }).click();
  await page.getByRole("button", { name: "Leave without saving" }).click();
  await expect(page).toHaveURL(`${SITE}/content?type=article`);
});

test("blocks move with the keyboard, and a removed one comes back", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...ENTRIES, [DOCUMENT]: [200, { language: "en", number: 4, document: {} }] });
  await page.goto(STORY);
  await page.getByRole("button", { name: "Move Quote 1 down" }).press("Enter");
  await expect(page.getByText("Quote 1 is now number 2 of 2.")).toBeAttached();
  await expect(page.getByRole("button", { name: "Move Quote 2 down" })).toBeFocused();
  await page.getByRole("button", { name: "Remove Gallery 1" }).click();
  await page.getByRole("button", { name: "Put it back" }).click();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("Saved as version 4.")).toBeVisible();
  expect(writes(sent)[0].document.sections.map(({ _key }) => _key)).toEqual(["b2", "a1"]);
});

test("a block is dragged to another place", async ({ page, isMobile }) => {
  test.skip(isMobile, "On phones the buttons move a block.");
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await page.goto(STORY);
  const rows = page.getByRole("list", { name: "Sections" }).getByRole("listitem");
  await expect(rows.first()).toContainText("First quote");
  // The editor appears once the page is ready, and dragging works from then on.
  await expect(body(page)).toBeVisible();
  await rows
    .first()
    .locator("[draggable]")
    .dragTo(rows.last(), { targetPosition: { x: 200, y: 50 } });
  await expect(rows.last()).toContainText("First quote");
});

test("a deleted entry and a viewer change nothing", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  for (const path of [`${SITE}/content/${id(124)}`, `${VIEWER}/content/${id(120)}`]) {
    await page.goto(path);
    await expect(page.getByLabel("Title")).toHaveAttribute("readonly");
    await expect(page.getByText("Opening hours", { exact: true })).toHaveCount(path.startsWith(VIEWER) ? 1 : 0);
    await expect(page.locator("[contenteditable]")).toHaveCount(0);
    for (const name of ["Save draft", "Add quote", "Delete entry"]) {
      await expect(page.getByRole("button", { name })).toHaveCount(0);
    }
  }
  await page.goto(`${SITE}/content/${id(124)}`);
  await expect(page.getByRole("button", { name: "Restore entry" })).toBeVisible();
});

test("an earlier version is compared and used again", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...ENTRIES,
    [DOCUMENT]: [200, { language: "en", number: 4, document: {} }],
  });
  await page.goto(`${STORY}/versions?language=en&number=1`);
  const change = page.locator("dl > div").filter({ hasText: "Title" });
  await expect(change).toContainText("A story about weaving");
  await expect(page.locator("dl > div").filter({ hasText: "Sections" })).toContainText("Quote: First quote");
  await page.getByRole("button", { name: "Use version 1 again" }).click();
  await page.getByRole("button", { name: "Use it again" }).click();
  await expect(page.getByText("Version 1 counts again.")).toBeVisible();
  expect(writes(sent)[0]).toMatchObject({ language: "en", number: 3, document: { title: "A story" } });
});

/** The text editor is loaded last, so buttons work once it is there. */
async function openStory(page) {
  await page.goto(STORY);
  await expect(body(page)).toBeVisible();
}

test("a value that a new kind cannot read is shown until there is another one", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const address = `/entries/${id(122)}/document`;
  const sent = await answerApi(page, {
    ...ENTRIES,
    [`POST ${SITE}${address}`]: [200, { language: "en", number: 2, document: {}, kept: [] }],
  });
  await page.goto(`${SITE}/content/${id(122)}`);
  const note = page.getByText(/^Price has a new kind, and the earlier value of this entry does not fit/);
  await expect(note).toBeVisible();
  await expect(page.getByText(/^The earlier value 12.505 has more than 2 decimal places/)).toBeVisible();
  await expectNoProblems(page, "an entry with a kept value");
  await expectNothingCutOff(page, "an entry with a kept value");
  await page.getByRole("button", { name: "Go to Price" }).click();
  const price = page.getByRole("spinbutton", { name: /^Price/ });
  await expect(price).toBeFocused();
  await expect(price).toHaveValue("");
  await page.keyboard.type("12.51");
  await expect(note).toBeHidden();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("Saved as version 2.")).toBeVisible();
  expect(writes(sent)[0].document.price).toBe(12.51);
  expect(problems).toEqual([]);
});

test("what is typed while a save is on its way is kept", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  let answer;
  const asked = new Promise((resolve) => (answer = resolve));
  await page.route(`**/api/v1${SITE}/entries/${id(120)}/document`, async (route) => {
    const { document } = route.request().postDataJSON();
    await asked;
    await route.fulfill({ json: { language: "en", number: 4, document, kept: [] } });
  });
  await openStory(page);
  await page.getByLabel("Title").fill("First");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByRole("button", { name: "Saving..." })).toBeVisible();
  await page.getByLabel("Title").fill("First and second");
  answer();
  await expect(page.getByText("Saved as version 4.")).toBeVisible();
  await expect(page.getByLabel("Title")).toHaveValue("First and second");
  await expect(page.getByText("Not saved yet")).toBeVisible();
});

const PUBLISH = `POST ${SITE}/entries/${id(120)}/publish`;

test("an entry is published after a question, and says what is missing", async ({ page }) => {
  await signInAs(page, "owner");
  const other = { id: id(121), title: "Another story", type: "article" };
  const sent = await answerApi(page, {
    ...ENTRIES,
    [PUBLISH]: [
      [409, { code: "main_language_first", message: "Publish the main language first." }],
      [200, { entry: {}, missing: [other] }],
    ],
  });
  await openStory(page);
  await expect(page.getByText("Not published")).toHaveCount(0);
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  const question = page.getByRole("group", { name: "Publish version 3 in English?" });
  await expectNoProblems(page, "publish question");
  await question.getByLabel("Where").selectOption("Staging");
  await expect(question.getByText(/Production does not change/)).toBeVisible();
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(question.getByText("Publish the main language first.")).toBeVisible();
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(page.getByText(/Version 3 is published. It points to Another story/)).toBeVisible();
  expect(writes(sent)[1]).toEqual({ environment: "staging", language: "en", number: 3 });
});

test("a value that is needed to publish is shown at its field", async ({ page }) => {
  await signInAs(page, "owner");
  const problems = [{ path: "teaser", problem: "required" }];
  await answerApi(page, { ...ENTRIES, [PUBLISH]: [422, { code: "invalid_content", problems }] });
  await openStory(page);
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  await page
    .getByRole("group", { name: /^Publish version/ })
    .getByRole("button", { name: "Publish" })
    .click();
  await expect(page.getByText("Nothing was published. These values need fixing:")).toBeVisible();
  await expect(page.getByLabel("Teaser")).toBeFocused();
});

test("what is not saved cannot be published, and a viewer publishes nothing", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await openStory(page);
  await page.getByLabel("Title").fill("Changed");
  await expect(page.getByRole("button", { name: "Publish", exact: true })).toHaveCount(0);
  await page.goto(`${VIEWER}/content/${id(120)}`);
  await expect(page.getByRole("heading", { name: "On websites" })).toBeVisible();
  for (const name of ["Publish", "Take offline from production"]) {
    await expect(page.getByRole("button", { name, exact: true })).toHaveCount(0);
  }
});

test("an entry is taken offline from one environment", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...ENTRIES,
    [`POST ${SITE}/entries/${id(120)}/unpublish`]: [200, {}],
  });
  await openStory(page);
  await page.getByRole("button", { name: "Take offline from production" }).click();
  await expect(page.getByText("Websites stop showing it, in every language.", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Take offline", exact: true }).click();
  await expect(page.getByText("The copy on production is offline.")).toBeVisible();
  expect(writes(sent)).toEqual([{ environment: "production", language: "en" }]);
});

const PREVIEW = `POST ${SITE}/entries/${id(120)}/preview`;
const inMinutes = (minutes) => new Date(Date.now() + minutes * 60_000).toISOString();
const preview = (name) => ({
  url: `http://localhost:8100/articles/${name}`,
  origin: "http://localhost:8100",
  token: "test-preview-token",
  ends_at: inMinutes(10),
});

test("the website gets the token of the preview from the Studio", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...ENTRIES, [PREVIEW]: [200, preview("a-story")] });
  await page.goto(STORY);
  await page.getByRole("link", { name: "Preview" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Preview of A story about weaving");
  const website = page.frameLocator("iframe");
  await expect(website.getByText("http://127.0.0.1:3100 rushwork:preview test-preview-token")).toBeVisible();
  await page.getByRole("radio", { name: "Phone" }).check();
  await expect.poll(async () => (await page.locator("iframe").boundingBox()).width).toBeLessThanOrEqual(390);
  expect(writes(sent)[0]).toEqual({ environment: "production", language: "en" });
  await expectNoProblems(page, "preview");
  await expectNothingCutOff(page, "preview");
  await page.getByRole("radio", { name: "Development" }).check();
  await expect.poll(() => writes(sent).at(-1).environment).toBe("development");
  expect(problems).toEqual([]);
});

test("another website than the chosen one never gets the token", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [PREVIEW]: [200, { ...preview("a-story"), origin: "https://www.example.com" }] });
  await page.goto(`${STORY}/preview`);
  await expect(page.frameLocator("iframe").getByText("Waiting")).toBeVisible();
  await expect(page.getByText(/The website did not ask for the draft/)).toBeVisible({ timeout: 12_000 });
  await expect(page.frameLocator("iframe").getByText("Waiting")).toBeVisible();
});

test("a preview without an address says what to do", async ({ page }) => {
  await signInAs(page, "owner");
  const message = "Fill in the address of the entry and save it first.";
  await answerApi(page, { [PREVIEW]: [409, { code: "no_address", message }] });
  await page.goto(`${STORY}/preview`);
  await expect(page.getByText(message)).toBeVisible();
  await expect(page.locator("iframe")).toHaveCount(0);
});

test("the website for previews is set for each environment", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `PATCH ${SITE}/environments/${id(62)}`;
  const sent = await answerApi(page, {
    [path]: [
      [422, { code: "invalid_fields", fields: { preview_origin: "not_verified" } }],
      [200, {}],
    ],
  });
  await page.goto(`${SITE}/environments/${id(62)}`);
  await page.getByRole("button", { name: "Choose a website" }).click();
  const website = page.getByLabel("Website for previews of staging, optional");
  await expect(website).toBeFocused();
  const save = page.getByRole("button", { name: "Save website" });
  await website.fill("staging.example.com");
  await save.click();
  await expect(page.getByText(/This is no verified website/)).toBeVisible();
  await website.fill("https://staging.example.com");
  await save.click();
  await expect(page.getByText("Previews of staging use https://staging.example.com.")).toBeVisible();
  expect(writes(sent)[1]).toEqual({ preview_origin: "https://staging.example.com" });
});

test("the states of the list compare with the chosen environment", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/content`);
  await expect(page.getByText("The states compare with production.")).toBeVisible();
  await page.getByRole("button", { name: /^Environment:/ }).click();
  await page.getByRole("menuitemradio", { name: "Development" }).click();
  await expect(page.getByText(/The states compare with development/)).toBeVisible();
  await page.goto(STORY);
  await expect(page.getByRole("button", { name: /^Environment:/ })).toHaveCount(0);
});

test("entries are filtered in the address", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/content`);
  await page.getByLabel("Type").selectOption("Article");
  await expect(page).toHaveURL(`${SITE}/content?type=article`);
  await page.getByLabel("State").selectOption("Live, with changes");
  await expect(page).toHaveURL(`${SITE}/content?type=article&state=changed`);
  await page.getByLabel("Search titles").fill("weaving");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(`${SITE}/content?type=article&state=changed&q=weaving`);
  await expect(page.getByRole("link", { name: "A story about weaving", exact: true })).toBeVisible();
});

test("a wrong number says which ones are allowed", async ({ page }) => {
  await signInAs(page, "owner");
  const problems = [{ path: "price", problem: "too_small", expected: 0 }];
  await answerApi(page, { ...ENTRIES, [DOCUMENT]: [422, { code: "invalid_content", problems }] });
  await openStory(page);
  await page.getByLabel("Price").fill("-5");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("Use 0 or more.")).toHaveCount(2);
});

test("a refusal of one environment is gone when another one is chosen", async ({ page }) => {
  await signInAs(page, "owner");
  const refusal = "Someone else has to approve this version before it goes to production.";
  await answerApi(page, { ...ENTRIES, [PUBLISH]: [409, { code: "review_needed", message: refusal }] });
  await openStory(page);
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  const question = page.getByRole("group", { name: "Publish version 3 in English?" });
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(question.getByText(refusal)).toBeVisible();
  await question.getByLabel("Where").selectOption("Development");
  await expect(question.getByText(refusal)).toHaveCount(0);
});

test("unknown words in the address break no page", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/content?state=xyz`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Content");
  await expect(page.getByLabel("State")).toHaveValue("");
  await expect(page.getByRole("link", { name: "A story about weaving", exact: true })).toBeVisible();
  await page.goto(`${SITE}/content?after=xyz`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("There is nothing here");
});

test("blocks are added, undone and sent without any HTML", async ({ page, isMobile }) => {
  test.skip(isMobile, "The keys are those of a computer.");
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...ENTRIES, [DOCUMENT]: [200, { language: "en", number: 4, document: {} }] });
  await openStory(page);
  await body(page).click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.keyboard.type("/quo");
  await page.keyboard.press("Enter");
  await page.keyboard.type("<b onclick=alert(1)>Calm</b>");
  await expect(page.getByRole("group", { name: "Block 2 of 4, Quote" })).toBeVisible();
  await expectNoProblems(page, "blocks");
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await page.getByRole("button", { name: "Redo", exact: true }).click();
  await page.keyboard.press("Control+s");
  await expect(page.getByText("Saved as version 4.")).toBeVisible();
  const { blocks } = writes(sent)[0].document.body;
  expect(blocks.map(({ type }) => type)).toEqual(["paragraph", "quote", "header", "list"]);
  expect(blocks[1].data).toEqual({ text: [{ text: "<b onclick=alert(1)>Calm</b>" }], caption: [] });
  expect(problems).toEqual([]);
});

test("undo in a text stays in this text", async ({ page, isMobile }) => {
  test.skip(isMobile, "The keys are those of a computer.");
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await openStory(page);
  const title = page.getByLabel("Title", { exact: true });
  await title.click();
  await page.keyboard.press("End");
  await page.keyboard.type(", part two");
  const typed = await title.inputValue();
  const before = await body(page).textContent();
  await body(page).click();
  await page.keyboard.type("One ");
  await expect(body(page)).not.toHaveText(before);
  // A held key goes on while the blocks are drawn again.
  await page.keyboard.down("Control");
  for (let count = 0; count < 40; count++) await page.keyboard.down("z");
  await page.keyboard.up("z");
  await page.keyboard.up("Control");
  await expect(body(page)).toHaveText(before);
  await expect(title).toHaveValue(typed);
});

test("three quick clicks choose the whole paragraph", async ({ page, isMobile }) => {
  test.skip(isMobile, "Fingers choose words in another way.");
  await signInAs(page, "owner");
  const sent = await answerApi(page, { ...ENTRIES, [DOCUMENT]: [200, { language: "en", number: 4, document: {} }] });
  await openStory(page);
  const before = await body(page).textContent();
  const { x, y } = await body(page).boundingBox();
  await page.mouse.move(x + 30, y + 12);
  // The bar for bold comes with the second click. It must not take the place that the third one hits.
  for (const clickCount of [1, 2, 3]) {
    await page.mouse.down({ clickCount });
    await page.mouse.up({ clickCount });
    await page.waitForTimeout(120);
  }
  expect(await page.evaluate(() => getSelection().toString().trim())).toBe(before.trim());
  await expect(page.getByRole("button", { name: "Bold" })).toBeVisible();
  await page.keyboard.type("Something else");
  await page.keyboard.press("Control+s");
  await expect(page.getByText("Saved as version 4.")).toBeVisible();
  expect(writes(sent)[0].document.body.blocks[0].data.text).toEqual([{ text: "Something else" }]);
});

test("the bar for bold leaves with the field, also when the words stay chosen", async ({ page, isMobile }) => {
  test.skip(isMobile, "The keys are those of a computer.");
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await openStory(page);
  await body(page).click();
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+End");
  const bold = page.getByRole("button", { name: "Bold" });
  await expect(bold).toBeVisible();
  await page
    .getByLabel(/^Featured/)
    .first()
    .click();
  await expect(bold).toHaveCount(0);
});

test("the list of blocks stays inside the window", async ({ page, isMobile }) => {
  test.skip(isMobile, "On phones the list stands in the page.");
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await openStory(page);
  // The line stands close to the lower end of the window.
  await body(page).evaluate((line) => scrollBy(0, line.getBoundingClientRect().bottom - innerHeight + 40));
  const from = await page.evaluate(() => scrollY);
  await body(page).click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.keyboard.type("/");
  const list = page.getByRole("group", { name: "Add a block" });
  await expect(list).toBeVisible();
  const { y, height } = await list.boundingBox();
  expect(y).toBeGreaterThanOrEqual(0);
  expect(y + height).toBeLessThanOrEqual(page.viewportSize().height);
  // The page did not jump away from the line that somebody writes in.
  expect(Math.abs((await page.evaluate(() => scrollY)) - from)).toBeLessThan(120);
});

test("a type that changed while somebody writes takes the text along", async ({ page }) => {
  await signInAs(page, "owner");
  const kept = { settings: {}, help: "", required: false, localized: true, retired_at: null };
  const renamed = { ...kept, id: id(200), key: "headline", name: "Headline", shape: { kind: "text", longest: 120 } };
  const type = { id: id(100), kind: "collection", key: "article", name: "Article", version: 3, fields: [renamed] };
  const sent = await answerApi(page, {
    ...ENTRIES,
    [DOCUMENT]: [
      [409, { code: "type_changed" }],
      [200, { language: "en", number: 4, document: {} }],
    ],
    [`GET ${SITE}/types`]: [200, { types: [type], drafts: [] }],
  });
  await openStory(page);
  await page.getByLabel("Title").fill("Written meanwhile");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByLabel("Headline")).toHaveValue("Written meanwhile");
  await expectNoProblems(page, "the type changed");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText("Saved as version 4.")).toBeVisible();
  expect(writes(sent).map(({ type_version }) => type_version)).toEqual([2, 3]);
  expect(writes(sent)[1].document.headline).toBe("Written meanwhile");
});

test("an entry from before the blocks says that nothing changes until it is saved", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, ENTRIES);
  await page.goto(`${SITE}/content/${id(121)}`);
  await expect(page.getByText(/written with the earlier editor/)).toBeVisible();
});
