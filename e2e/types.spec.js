import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const VIEWER = "/projects/second-project-a1b2";
const ARTICLE = `${SITE}/types/article`;
const NOTICE = `${SITE}/types/notice`;
const DRAFT = `${SITE}/types/${id(100)}/draft`;
const writes = (sent) => sent.filter(({ body }) => body).map(({ body }) => body);
const fields = (page) => page.getByRole("list", { name: "Fields", exact: true }).getByRole("listitem");

/** What the server answers to a saved draft: the fields with their IDs, and what is different. */
const saved = (body, more) => ({
  type_id: id(100),
  revision: 1,
  based_on: 2,
  fields: body.fields.map((field, index) => ({ ...field, id: field.id ?? id(300 + index) })),
  changes: [{ id: id(300), key: "x", name: "X", changes: ["new"], old_key: null, settings: [] }],
  moved: false,
  changed_at: "2026-10-05T22:50:00Z",
  changed_by: "Your Name",
  ...more,
});

async function answerDraft(page) {
  const sent = [];
  await page.route(`**/api/v1${DRAFT}`, async (route) => {
    const body = route.request().postDataJSON();
    sent.push(body);
    await route.fulfill({ json: saved(body) });
  });
  return sent;
}

/** On a narrow page the kinds are behind a button. */
async function addField(page, kind) {
  const button = page.getByRole("button", { name: "Add a field" });
  if (await button.isVisible()) await button.click();
  await page.getByRole("button", { name: kind, exact: true }).filter({ visible: true }).click();
}

test("a field is added, set up and saved in a draft", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  await answerApi(page);
  const sent = await answerDraft(page);
  await page.goto(ARTICLE);
  await expect(page.getByRole("button", { name: "Save draft" })).toHaveCount(0);
  await addField(page, "Choice");
  await expect(page.getByLabel("Name", { exact: true })).toBeFocused();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("Weight");
  await expect(page.getByLabel("API name")).toHaveValue("weight");
  await page.getByLabel("API name").fill("old_color");
  await expect(page.getByText(/A retired field has this API name/)).toBeVisible();
  await page.getByLabel("API name").fill("weight");
  await page.getByRole("tab", { name: "Rules" }).click();
  await page.getByRole("button", { name: "Add option" }).click();
  await expect(page.getByLabel("Option 1", { exact: true })).toBeFocused();
  await page.keyboard.type("Very strong");
  await page.getByLabel("More than one").check();
  await page.getByLabel("Needed to publish").check();
  await expectNoProblems(page, "a field with its rules");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/The draft is saved. Development still uses version 2/)).toBeVisible();
  expect(sent).toHaveLength(1);
  expect(sent[0]).toMatchObject({ revision: 0, based_on: 2 });
  expect(sent[0].fields).toHaveLength(17);
  expect(sent[0].fields.find(({ id }) => !id)).toEqual({
    key: "weight",
    name: "Weight",
    help: "",
    shape: { kind: "choice", options: [{ key: "very_strong", name: "Very strong" }], many: true },
    required: true,
    localized: false,
    settings: {},
    retired: false,
  });
  expect(problems).toEqual([]);
});

test("typing replaces the name of the kind in a new field", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  await page.goto(ARTICLE);
  await addField(page, "Number");
  await expect(page.getByLabel("Name", { exact: true })).toBeFocused();
  await page.keyboard.type("Stock");
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("Stock");
  await expect(page.getByLabel("API name")).toHaveValue("stock");
});

test("fields are ordered by keyboard, retired and brought back", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  const sent = await answerDraft(page);
  await page.goto(ARTICLE);
  await page.getByRole("button", { name: "Move Address up" }).press("Enter");
  await expect(fields(page).first()).toContainText("address");
  await expect(page.getByText(/Address moved to place 1 of 15/)).toBeAttached();
  await page.getByRole("button", { name: /^Title title/ }).click();
  await page.getByRole("button", { name: "Retire field" }).click();
  await page.getByRole("button", { name: "Bring back Old color" }).click();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/The draft is saved/)).toBeVisible();
  expect(sent[0].fields.slice(0, 2).map(({ id, retired }) => [id, retired])).toEqual([
    [id(201), false],
    [id(200), true],
  ]);
  expect(sent[0].fields.find(({ key }) => key === "old_color").retired).toBe(false);
});

/** Opens the form of the condition of a field, and lets `source` decide. */
async function showOnlyWhen(page, field, source) {
  await page.getByRole("button", { name: field }).click();
  await page.getByRole("tab", { name: "Appearance" }).click();
  await page.getByLabel("Show this field").selectOption("when");
  await page.getByLabel("Field", { exact: true }).selectOption(source);
}

test("a condition stays with its field while a name is typed that another field has", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  const sent = await answerDraft(page);
  await page.goto(ARTICLE);
  await showOnlyWhen(page, /^Source source/, "featured");
  await showOnlyWhen(page, /^Day day/, "emphasis");
  await page.getByRole("button", { name: /^Featured featured/ }).click();
  await page.getByRole("tab", { name: "General" }).click();
  await page.getByLabel("API name").click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("emphasis");
  await expect(page.getByText(/Another field has this API name/)).toBeVisible();
  await page.keyboard.type("_2");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/The draft is saved/)).toBeVisible();
  const conditions = sent[0].fields.filter(({ settings }) => settings.visible_when);
  expect(conditions.map(({ key, settings }) => [key, settings.visible_when.field])).toEqual([
    ["day", "emphasis"],
    ["source", "emphasis_2"],
  ]);
});

test("the preview opens parts inside of other parts", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  await page.goto(ARTICLE);
  await page.getByRole("radio", { name: "Preview" }).check();
  await page.getByRole("button", { name: "Add gallery" }).click();
  await page.getByRole("group", { name: "Quotes" }).getByRole("button", { name: "Add quote" }).click();
  await expect(page.getByRole("heading", { name: "Quote", exact: true })).toBeVisible();
  await page.getByLabel("Person").fill("Somebody");
  await expectNoProblems(page, "a part in the preview");
  await expectNothingCutOff(page, "a part in the preview");
  await page.getByRole("button", { name: "Back to Gallery" }).click();
  await page.getByRole("button", { name: "Open Quote 1" }).click();
  await expect(page.getByLabel("Person")).toHaveValue("Somebody");
  await page.getByRole("button", { name: "Back to Gallery" }).click();
  await page.getByRole("button", { name: "Back to the whole form" }).click();
  await expect(page.getByLabel("Title")).toBeVisible();
});

test("settings are shown as text", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  await page.goto(ARTICLE);
  const script = "<img src=x onerror=window.ran=1>";
  await page.getByRole("button", { name: /^Title title/ }).click();
  await page.getByLabel("Name", { exact: true }).fill(script);
  await page.getByLabel("Help for editors, optional").fill(script);
  await page.getByRole("tab", { name: "Appearance" }).click();
  await page.getByLabel("Section, optional").fill(script);
  await page.getByLabel(/^Example inside the empty field/).fill(script);
  await page.getByRole("radio", { name: "Preview" }).check();
  await expect(page.getByText(script).first()).toBeVisible();
  await expect(page.locator('img[src="x"]')).toHaveCount(0);
  expect(await page.evaluate(() => window.ran)).toBeUndefined();
});

test("somebody else's draft is never replaced without a question", async ({ page }) => {
  await signInAs(page, "owner");
  const theirs = {
    ...saved({ fields: [{ id: id(200), key: "title", name: "Their title", shape: { kind: "text", longest: 120 } }] }),
    revision: 7,
    changed_by: "Second Owner",
  };
  const sent = await answerApi(page, {
    [`PUT ${DRAFT}`]: [
      [409, { code: "changed_meanwhile" }],
      [200, { ...theirs, revision: 8 }],
    ],
    [`GET ${DRAFT}`]: [200, theirs],
  });
  await page.goto(ARTICLE);
  await page.getByRole("button", { name: "Move Address up" }).click();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/Second Owner saved this draft/)).toBeVisible();
  await page.getByRole("button", { name: "See what is different" }).click();
  await expectNoProblems(page, "a conflict");
  await expectNothingCutOff(page, "a conflict");
  await page.getByRole("button", { name: "Save mine over it" }).click();
  await expect(page.getByText(/Second Owner saved this draft/)).toHaveCount(0);
  expect(writes(sent).map(({ revision }) => revision)).toEqual([0, 7]);
});

test("a draft that is not saved is not lost by a click", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  await page.goto(ARTICLE);
  await page.getByRole("button", { name: "Move Address up" }).click();
  await page.getByRole("link", { name: "Versions", exact: true }).click();
  await expect(page.getByRole("group", { name: "Leave without saving?" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(ARTICLE);
  await page.getByRole("link", { name: "Versions", exact: true }).click();
  await page.getByRole("button", { name: "Leave without saving" }).click();
  await expect(page).toHaveURL(`${ARTICLE}/versions`);
});

const REVIEW = {
  revision: 4,
  based_on: 2,
  number: 3,
  changes: [
    {
      ...{ id: id(260), key: "urgent", name: "Urgent" },
      ...{ changes: ["new"], old_key: null, settings: [] },
    },
  ],
  moved: false,
  problems: [],
  effects: {
    types: [
      {
        ...{ key: "notice", name: "Notice", entries: 2 },
        fields: [{ id: id(260), within: null, holding: 0, filled: 2, unfit: 1, missing: 0, hidden: 0, empty: 0 }],
      },
    ],
    approvals: 0,
    misfits: [
      {
        ...{ entry: id(125), title: "A notice to approve", type: "notice", language: "en" },
        ...{ path: "urgent", problem: "wrong_kind" },
      },
    ],
    more: false,
  },
  environments: [
    { environment: "development", version: 2 },
    { environment: "production", version: 1 },
  ],
  made_private: [],
  websites: 1,
  keys: 0,
  apps: 0,
  seen: "seen-by-this-person",
};
const CHECK = `POST ${SITE}/types/${id(105)}/draft/check`;
const PUBLISH = `POST ${SITE}/types/${id(105)}/publish`;

test("the review says what happens, and publishing sends what was seen", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [CHECK]: [200, REVIEW], [PUBLISH]: [200, { number: 3, type: {}, jobs: [] }] });
  await page.goto(NOTICE);
  await page.getByRole("button", { name: "Review changes" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Review changes to Notice");
  await expect(page.getByText("Values that do not fit").first()).toBeVisible();
  for (const theme of ["dark", "light"]) {
    await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
    await expectNoProblems(page, `review ${theme}`);
  }
  await expectNothingCutOff(page, "review");
  const publish = page.getByRole("button", { name: "Publish version 3" });
  await expect(publish).toBeDisabled();
  await page.getByLabel(/^Publish although 1 value/).check();
  await publish.click();
  await expect(page).toHaveURL(NOTICE);
  expect(writes(sent)).toEqual([{ revision: 4, seen: "seen-by-this-person", fill: [] }]);
  expect(problems).toEqual([]);
});

test("a key counts as a reader, and a private field changes nothing for websites", async ({ page }) => {
  await signInAs(page, "owner");
  const changes = [{ id: id(260), key: "urgent", name: "Urgent", changes: ["new"], old_key: null, settings: [] }];
  const review = { ...REVIEW, changes, websites: 0, effects: { types: [], approvals: 0, misfits: [], more: false } };
  await answerApi(page, {
    [CHECK]: [
      [200, { ...review, keys: 2 }],
      [200, { ...review, keys: 0 }],
    ],
  });
  await page.goto(`${NOTICE}/review`);
  await expect(page.getByText(/2 API keys/)).toBeVisible();
  await page.goto(`${NOTICE}/review`);
  await expect(page.getByText("No website, no API key and no app reads development.")).toBeVisible();
});

test("a kind changes only to one that keeps the values", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  await answerApi(page);
  const sent = await answerDraft(page);
  await page.goto(ARTICLE);
  await page.getByRole("button", { name: /^Price price/ }).click();
  await page.getByRole("button", { name: "Change kind" }).click();
  const kinds = page.getByRole("group", { name: "New kind" });
  await expect(kinds.getByRole("radio")).toHaveCount(3);
  await expect(kinds.getByLabel(/^Number/)).toBeFocused();
  await expectNoProblems(page, "a change of kind");
  await expectNothingCutOff(page, "a change of kind");
  // Another width puts the settings in another place, where they open afresh.
  await page.getByRole("button", { name: "Change kind" }).click();
  await expect(kinds.getByLabel(/^Number/)).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(kinds.getByLabel(/^Decimal/)).toBeChecked();
  await page.getByRole("button", { name: "Use this kind" }).click();
  await expect(page.getByRole("button", { name: "Change kind" })).toBeFocused();
  await expect(fields(page).filter({ hasText: "price" })).toContainText("Kind changed");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/The draft is saved/)).toBeVisible();
  const price = sent[0].fields.find(({ key }) => key === "price");
  expect(price.shape).toMatchObject({ kind: "decimal", places: 2, least: "0" });
  expect(price.settings).toEqual({ unit: "KES", filter: true });
  expect(problems).toEqual([]);
});

test("the review of another kind asks for what is lost, and offers to fill a new field", async ({ page }) => {
  await signInAs(page, "owner");
  const [notice] = REVIEW.effects.types;
  const changed = { ...notice.fields[0], id: id(221), unfit: 2 };
  const review = {
    ...REVIEW,
    changes: [
      {
        id: id(221),
        key: "size",
        name: "Size",
        changes: ["kind_changed"],
        old_key: null,
        settings: ["places", "whole"],
      },
      ...REVIEW.changes,
    ],
    effects: {
      ...REVIEW.effects,
      types: [{ ...notice, fields: [changed, { ...notice.fields[0], unfit: 0, empty: 128 }] }],
      misfits: [{ ...REVIEW.effects.misfits[0], path: "size", problem: "too_many_places", expected: 2 }],
      approvals: 2,
    },
  };
  const work = { id: id(270), kind: "fill", version: 3, field_id: id(260), state: "waiting" };
  const sent = await answerApi(page, {
    [CHECK]: [200, review],
    [PUBLISH]: [200, { number: 3, type: {}, jobs: [work] }],
  });
  await page.goto(`${NOTICE}/review`);
  await expect(page.getByText(/^2 values do not fit. You can publish, but Size will be empty/)).toBeVisible();
  await expect(page.getByText("It has more than 2 decimal places.").filter({ visible: true }).first()).toBeVisible();
  await expect(
    page
      .getByText(/^Size(: It has more|$)/)
      .filter({ visible: true })
      .first(),
  ).toBeVisible();
  await expect(page.getByText(/^size(: It has more|$)/)).toHaveCount(0);
  await expect(page.getByText(/^2 approved entries need a new approval, because Size changed its kind/)).toBeVisible();
  await expect(page.getByText("The kind changes from Number to Decimal, with 2 decimal places.")).toBeVisible();
  await expectNoProblems(page, "review of another kind");
  await expectNothingCutOff(page, "review of another kind");
  await page.getByLabel(/^Publish with 2 empty values of Size/).check();
  await page.getByLabel(/^Set Urgent to No in 128 entries/).check();
  await page.getByRole("button", { name: "Publish version 3" }).click();
  await expect(page).toHaveURL(`${NOTICE}/versions`);
  expect(writes(sent)).toEqual([{ revision: 4, seen: "seen-by-this-person", fill: [id(260)] }]);
});

test("stopped work can go on", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const running = { id: id(270), kind: "fill", version: 2, field_id: id(220), state: "running" };
  const sent = await answerApi(page, {
    [`POST ${SITE}/types/${id(105)}/jobs/${id(270)}/retry`]: [
      200,
      { ...running, total: 128, done: 84, skipped: 0, problem: null, stopped_by: null },
    ],
  });
  await page.goto(`${NOTICE}/versions`);
  await expect(
    page.getByText(/^84 of 128 entries are done and stay as they are. In the other 44, Title is empty/),
  ).toBeVisible();
  await expect(page.getByText("Take private values out of the copies in production")).toBeVisible();
  await expectNoProblems(page, "work in the background");
  await expectNothingCutOff(page, "work in the background");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "84");
  expect(sent).toHaveLength(1);
  expect(problems).toEqual([]);
});

test("a rule that could not start names the entries, and starts again", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const job = { id: id(272), kind: "unique", version: 2, field_id: id(220), environment: "development" };
  const sent = await answerApi(page, {
    [`POST ${SITE}/types/${id(105)}/jobs/${id(272)}/retry`]: [
      200,
      { ...job, state: "waiting", total: 0, done: 0, skipped: 0, problem: null, stopped_by: null, entries: [] },
    ],
  });
  await page.goto(`${NOTICE}/versions`);
  await expect(page.getByText("A rule of version 2 is not active yet.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "No two entries the same, for Title" })).toBeVisible();
  await expect(page.getByText(/^The rule did not start, because 2 entries share a value/)).toBeVisible();
  await expect(page.getByRole("link", { name: "Table lamp" })).toHaveAttribute("href", `${SITE}/content/${id(1)}`);
  await expect(page.getByRole("link", { name: "an entry without a title" })).toBeVisible();
  await expect(page.getByText("Websites can filter and sort by Size in production.")).toBeVisible();
  await expectNoProblems(page, "a rule that could not start");
  await expectNothingCutOff(page, "a rule that could not start");
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByText(/Until then, entries can have the same value/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Stop: No two entries the same, for Title" })).toBeVisible();
  expect(sent).toHaveLength(1);
  expect(problems).toEqual([]);
});

test("a field is prepared for filters, and a private one is not", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  await answerApi(page);
  const sent = await answerDraft(page);
  await page.goto(ARTICLE);
  await page.getByRole("button", { name: /^Title title/ }).click();
  await page.getByRole("tab", { name: "Rules" }).click();
  await page.getByLabel(/^No two entries the same/).check();
  await expect(fields(page).first()).toContainText("no two entries the same");
  await page.getByRole("tab", { name: "Appearance" }).click();
  await expect(page.getByText(/Not possible here, because no two entries may have the same value/)).toBeVisible();
  await page.getByRole("tab", { name: "API" }).click();
  const filter = page.getByLabel(/^Filter and sort/);
  await filter.check();
  await expectNoProblems(page, "filter and sort");
  await expectNothingCutOff(page, "filter and sort");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect(page.getByText(/The draft is saved/)).toBeVisible();
  expect(sent[0].fields[0].settings).toEqual({ unique: true, filter: true });
  await page.getByLabel(/^Private/).check();
  await expect(filter).not.toBeChecked();
  await expect(filter).toBeDisabled();
  await expect(page.getByText("Not possible for a private field.")).toBeVisible();
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1].fields[0].settings).toEqual({ unique: true, private: true });
  expect(problems).toEqual([]);
});

test("the API page shows how websites filter", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${ARTICLE}/api`);
  await expect(page.getByRole("heading", { name: "Filter and sort" })).toBeVisible();
  await expect(page.getByText("where.price.from=0&sort=price")).toBeVisible();
  await expect(page.getByRole("button", { name: "Copy price" })).toBeVisible();
  await expectNoProblems(page, "API of a type");
  await page.goto(`${NOTICE}/api?of=development`);
  await expect(page.getByText(/^No field is prepared for it/)).toBeVisible();
  await expectNothingCutOff(page, "API of a type");
});

test("a problem in the review leads to its field", async ({ page }) => {
  await signInAs(page, "owner");
  const wrong = {
    ...REVIEW,
    problems: [
      { field: id(260), key: "urgent", name: "Urgent", setting: "help", problem: "too_long" },
      { field: id(261), key: "linked", name: "Linked", setting: "shape", problem: "types_required" },
    ],
  };
  await answerApi(page, { [CHECK]: [200, wrong] });
  await page.goto(`${NOTICE}/review`);
  await expect(page.getByText("2 things have to be solved first. Nothing was changed.")).toBeVisible();
  await expect(page.getByText(/^It has nothing to choose from/).filter({ visible: true })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Publish version/ })).toHaveCount(0);
  await expectNoProblems(page, "problems");
  await page.getByRole("link", { name: "Open field Urgent" }).click();
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("Urgent");
});

test("an earlier version is compared, and becomes the draft after a question", async ({ page }) => {
  await signInAs(page, "owner");
  const from = `POST ${SITE}/types/${id(105)}/draft/from/1`;
  const sent = await answerApi(page, { [from]: [200, {}] });
  await page.goto(`${NOTICE}/versions`);
  await page.getByRole("link", { name: "Compare version 2" }).click();
  await expect(page.getByText("urgent").first()).toBeVisible();
  await page.goBack();
  await page.getByRole("button", { name: "Open as draft, version 1" }).click();
  const question = page.getByRole("group", { name: "Replace the draft with version 1?" });
  await expectNoProblems(page, "going back");
  await question.getByRole("button", { name: "Replace the draft" }).click();
  await expect(page).toHaveURL(NOTICE);
  await expect(page.getByText(/The draft is version 1 now/)).toBeVisible();
  expect(writes(sent)).toEqual([{ revision: 4 }]);
});

test("a viewer sees the fields and changes nothing", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page);
  for (const part of ["", "/versions", "/settings"]) {
    await page.goto(`${VIEWER}/types/article${part}`);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Article");
    for (const name of ["Add a field", "Save draft", "Review changes", "Archive type", "Delete type"]) {
      await expect(page.getByRole("button", { name })).toHaveCount(0);
    }
  }
});

test("a type gets its API name from its name until someone writes one", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`POST ${SITE}/types`]: [201, { id: id(100), key: "article", name: "Article", fields: [] }],
  });
  await page.goto(`${SITE}/types/new`);
  await page.getByRole("radio", { name: "Single" }).check();
  await page.getByLabel("Name", { exact: true }).fill("2 Größen & more");
  await expect(page.getByLabel("API name")).toHaveValue("gro_en_more");
  await page.getByLabel("API name").fill("sizes");
  await page.getByLabel("Name", { exact: true }).fill("Sizes of things");
  await expect(page.getByLabel("API name")).toHaveValue("sizes");
  await page.getByRole("button", { name: "Create type" }).click();
  await expect(page).toHaveURL(ARTICLE);
  expect(writes(sent)[0]).toMatchObject({ kind: "single", name: "Sizes of things", key: "sizes", description: "" });
});

test("a refused name says so only until it is another one", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, {
    [`POST ${SITE}/types`]: [422, { code: "invalid_fields", fields: { key: "invalid_key" } }],
  });
  await page.goto(`${SITE}/types/new`);
  await page.getByLabel("Name", { exact: true }).fill("New");
  await page.getByRole("button", { name: "Create type" }).click();
  await expect(page.getByText(/^Rushwork uses this name itself/)).toBeVisible();
  await page.getByLabel("Name", { exact: true }).fill("Brand");
  await expect(page.getByLabel("API name")).toHaveValue("brand");
  await expect(page.getByText(/^Rushwork uses this name itself/)).toHaveCount(0);
});

test("a type is archived after a question", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${SITE}/types/${id(100)}/archive`]: [200, {}] });
  await page.goto(`${ARTICLE}/settings`);
  await page.getByRole("button", { name: "Archive type" }).click();
  await expect(page.getByRole("group", { name: "Archive Article?" })).toBeVisible();
  await expectNoProblems(page, "archive question");
  await page.getByRole("button", { name: "Archive type" }).click();
  await expect(page.getByText("Article is archived.")).toBeVisible();
  expect(sent).toHaveLength(1);
});
