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
  [`${NEW}/types`]: "Content types",
  [`${SITE}/types/new`]: "Create a content type",
  [`${SITE}/types/article`]: "Article",
  [`${SITE}/types/quote`]: "Quote",
  [`${SITE}/types/empty`]: "Empty type",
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
    await expect(page.getByText("Loading the editor...")).toHaveCount(0);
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
  await page.getByRole("textbox", { name: "Body" }).click();
  await page.keyboard.type("Plain ");
  await page.getByRole("button", { name: "Bold" }).click();
  await expect(page.getByRole("textbox", { name: "Body" })).toBeFocused();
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
      type: "doc",
      content: [
        {
          type: "paragraph",
          content: [
            { type: "text", text: "Plain " },
            { type: "text", marks: [{ type: "bold" }], text: "bold" },
          ],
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
  await page.getByRole("textbox", { name: "Body" }).click();
  await page.keyboard.type("Read");
  await page.keyboard.press("Shift+Home");
  await page.getByRole("button", { name: "Link", exact: true }).click();
  await page.getByLabel("Link to").fill("javascript:alert(1)");
  await page.getByRole("button", { name: "Set link" }).click();
  await expect(page.getByText(/This link does not work/)).toBeVisible();
  await page.getByLabel("Link to").fill("/about");
  await page.keyboard.press("Enter");
  await expect(page.locator(".rich-text a")).toHaveAttribute("href", "/about");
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
  await expect(page.getByRole("textbox", { name: "Body" })).toBeVisible();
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
    await expect(page.getByRole("textbox", { name: "Body" })).toHaveAttribute("contenteditable", "false");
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

test("a field is added with the shape that was chosen", async ({ page }) => {
  await signInAs(page, "owner");
  const add = `POST ${SITE}/types/${id(100)}/fields`;
  const sent = await answerApi(page, {
    [add]: [
      [422, { code: "invalid_fields", fields: { key: "retired", shape: "same_option" } }],
      [201, { fields: [] }],
    ],
  });
  await page.goto(`${SITE}/types/article`);
  await page.getByRole("button", { name: "Add field" }).click();
  const form = page.locator("form").first();
  await form.getByLabel("Kind").selectOption("Choice");
  await form.getByLabel("Name", { exact: true }).fill("Old color");
  await expect(form.getByLabel("API name")).toHaveValue("old_color");
  await form.getByRole("button", { name: "Add option" }).click();
  await expect(form.getByLabel("Option 1", { exact: true })).toBeFocused();
  await page.keyboard.type("Very strong");
  await form.getByLabel("More than one").check();
  await form.getByLabel("Needed to publish").check();
  await form.getByRole("button", { name: "Add field" }).click();
  await expect(form.getByText(/A retired field has this API name/)).toBeVisible();
  await expect(form.getByText("Two options have the same API name.")).toBeVisible();
  await form.getByLabel("API name").fill("weight");
  await form.getByRole("button", { name: "Add field" }).click();
  await expect(page.getByText("Old color is added.")).toBeVisible();
  expect(writes(sent)[1]).toEqual({
    key: "weight",
    name: "Old color",
    help: "",
    shape: { kind: "choice", options: [{ key: "very_strong", name: "Very strong" }], many: true },
    required: true,
    localized: false,
  });
});

test("fields are ordered, retired and brought back", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`POST ${SITE}/types/${id(100)}/order`]: [200, {}],
    [`POST ${SITE}/fields/${id(200)}/retire`]: [200, { fields: [] }],
  });
  await page.goto(`${SITE}/types/article`);
  await page.getByRole("button", { name: "Move Address up" }).click();
  await expect(page.getByRole("list", { name: "Fields" }).getByRole("listitem").first()).toContainText("address");
  await expect.poll(() => writes(sent).length).toBe(1);
  expect(writes(sent)[0].fields.slice(0, 2)).toEqual([id(201), id(200)]);
  expect(writes(sent)[0].fields).toHaveLength(16);
  await page.getByRole("button", { name: "Retire Title" }).click();
  await page.getByRole("button", { name: "Retire field" }).click();
  await expect(page.getByText("Title is retired. You can bring it back below.")).toBeVisible();
});

test("a type gets its API name from its name until someone writes one", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${SITE}/types`]: [201, { key: "article", name: "Article" }] });
  await page.goto(`${SITE}/types/new`);
  await page.getByRole("radio", { name: "Single" }).check();
  await page.getByLabel("Name", { exact: true }).fill("2 Größen & more");
  await expect(page.getByLabel("API name")).toHaveValue("gro_en_more");
  await page.getByLabel("API name").fill("sizes");
  await page.getByLabel("Name", { exact: true }).fill("Sizes of things");
  await expect(page.getByLabel("API name")).toHaveValue("sizes");
  await page.getByRole("button", { name: "Create type" }).click();
  await expect(page).toHaveURL(`${SITE}/types/article`);
  expect(writes(sent)).toEqual([{ kind: "single", name: "Sizes of things", key: "sizes", description: "" }]);
});

/** The text editor is loaded last, so buttons work once it is there. */
async function openStory(page) {
  await page.goto(STORY);
  await expect(page.getByRole("textbox", { name: "Body" })).toBeVisible();
}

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
