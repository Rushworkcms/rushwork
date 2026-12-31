import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const RELEASES = `${SITE}/releases`;
const PROMOTIONS = `${SITE}/environments/${id(60)}/promotions`;

const PAGES = {
  [RELEASES]: "Releases",
  [`${RELEASES}?before=1`]: "Releases",
  "/projects/new-project-g7h8/releases": "Releases",
  [`${RELEASES}/new`]: "New release",
  [`${RELEASES}/new?from=production&to=development`]: "New release",
  "/projects/new-project-g7h8/releases/new": "New release",
  "/projects/third-project-c3d4/releases/new": "Nothing can be added here now",
  "/projects/second-project-a1b2/releases/new": "You cannot open this page",
  [`${RELEASES}/${id(230)}`]: "Release 5",
  [`${RELEASES}/${id(231)}`]: "Release 4",
  [`${RELEASES}/${id(232)}`]: "Release 3",
  [`${RELEASES}/${id(233)}`]: "Release 2",
  [`${RELEASES}/${id(234)}`]: "Release 1",
  [`${RELEASES}/${id(1)}`]: "There is nothing here",
};

for (const [path, title] of Object.entries(PAGES)) {
  test(`${path} is accessible, fits and has no errors`, async ({ page }) => {
    const problems = watchForProblems(page);
    await signInAs(page, "owner");
    const expected = await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    await expectNothingCutOff(page, path);
    for (const theme of ["dark", "light"]) {
      await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
      await expectNoProblems(page, `${path} ${theme}`);
    }
    expect(problems.filter((text) => expected.status() !== 404 || !text.includes("404"))).toEqual([]);
  });
}

const field = (name, change, more) => ({ name, change, required: false, ...more });
const TYPE = {
  id: id(100),
  key: "article",
  name: "Article",
  kind: "collection",
  state: "changed",
  fields: 15,
  changes: [
    field("Teaser", "new"),
    field("Old color", "retired", { filled_in: 41 }),
    field("Price", "renamed", { old_key: "price", new_key: "cost" }),
    field("Size", "kind_changed"),
  ],
};
const ENTRY = {
  id: id(120),
  title: "A story about weaving",
  type: "article",
  state: "changed",
  languages: [
    { language: "en", number: 3, before: 2, approved_by: "Second Owner" },
    { language: "de", number: 1, before: 1 },
  ],
  published_at: "2026-10-05T22:40:00Z",
  needs: [],
};
const GOOD = { problems: [], seen: "a1b2", types: [TYPE], entries: [ENTRY], only_there: 1 };

test("a release shows exactly what will happen, and starts once", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`POST ${PROMOTIONS}/check`]: [200, GOOD],
    [`POST ${PROMOTIONS}`]: [
      [409, { code: "changed_meanwhile" }],
      [0, {}],
      [202, { id: id(230) }],
    ],
  });
  await page.goto(RELEASES);
  await page.getByRole("link", { name: "New release" }).click();
  await expect(page).toHaveURL(`${RELEASES}/new`);
  await expect(page.getByText("124 others are the same in both. 1 entry exists only in production")).toBeVisible();
  const check = page.getByRole("button", { name: "Check release" });
  await check.click();
  await expect(page.getByText("Choose at least one content type or entry.")).toBeVisible();
  expect(sent).toEqual([]);

  await page.getByRole("checkbox", { name: /^A story about weaving/ }).check();
  await expect(page.getByRole("checkbox", { name: /^Article/ })).toHaveAccessibleName(/1 chosen entry uses it/);
  await page.getByRole("checkbox", { name: /^Article/ }).check();
  await expect(page.getByText("1 content type and 1 entry chosen")).toBeVisible();
  await check.click();

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Release to production");
  await expect(page.getByText("Checked just now. Everything that moves fits production.")).toBeVisible();
  await expect(
    page.getByText(
      "Teaser is new and may be empty. Old color is retired, so websites stop getting it at once. 41 published entries have a value there, and it stays in their versions. Price gets the API name cost, so websites no longer find it as price. Size holds another kind of value.",
    ),
  ).toBeVisible();
  await expect(
    page.getByText(
      "Changed. English: version 3 replaces version 2, approved by Second Owner. German: version 1 again, with the fields that were left out before.",
    ),
  ).toBeVisible();
  await expect(page.getByText("Production keeps its own.")).toBeVisible();
  await expect(page.getByText("1 entry that exists only in production")).toBeVisible();
  await expectNoProblems(page, "summary");
  await expectNothingCutOff(page, "summary");
  expect(sent[0].body).toEqual({ from: "development", types: [id(100)], entries: [id(120)] });

  // Something changed after the summary, so there is a new one.
  const start = page.getByRole("button", { name: "Release to production" });
  await start.click();
  await expect(page.getByText(/Something changed after you saw the summary/)).toBeVisible();
  await expectNoProblems(page, "summary again");
  // Without an answer nobody knows whether it started. The second try has the same ID.
  await start.click();
  await expect(page.getByText(/The server did not answer/)).toBeVisible();
  await start.click();
  await expect(page).toHaveURL(`${RELEASES}/${id(230)}`);
  const starts = sent.filter(({ path }) => path === PROMOTIONS).map(({ body }) => body);
  expect(starts).toHaveLength(3);
  expect(starts[1]).toEqual({ ...starts[0], id: starts[1].id });
  expect(starts[1].id).not.toBe(starts[0].id);
  expect(starts[2]).toEqual(starts[1]);
});

test("everything that is wrong stands in one list, with a way to solve it", async ({ page }) => {
  await signInAs(page, "owner");
  const about = { entry: id(120), title: "A story about weaving", language: "en", number: 3, can_add: false };
  const problems = [
    { ...about, problem: "review_needed" },
    { ...about, problem: "link_missing", path: "related/0", other: id(121), other_title: "Our drivers", can_add: true },
    { ...about, problem: "link_missing", path: "related/1", other: id(122), other_title: "Hidden" },
    { ...about, problem: "taken_live", path: "address", other: id(123), other_title: "Old one" },
    { ...about, problem: "taken_live", path: "title", other: id(123), other_title: "Same one" },
    { ...about, problem: "required", path: "teaser" },
    { ...about, problem: "types_not_released", type: "article", can_add: true },
    { problem: "component_missing", type: "article", other_type: "quote", can_add: true },
    { problem: "entry_deleted", entry: id(124), title: "Gone", can_add: false },
  ];
  const wrong = { ...GOOD, problems, seen: null };
  const sent = await answerApi(page, {
    [`POST ${PROMOTIONS}/check`]: [
      [200, wrong],
      [429, { code: "too_many", retry_after_seconds: 120 }],
      [200, { ...wrong, problems: problems.slice(0, 1) }],
      [200, GOOD],
    ],
  });
  await page.goto(`${RELEASES}/new`);
  await page.getByRole("button", { name: "Choose all of the entries" }).click();
  await page.getByRole("button", { name: "Check release" }).click();
  await expect(page.getByText("9 things have to be solved first. Nothing was changed.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Release to production" })).toHaveCount(0);
  for (const words of [
    "Production needs an approval for this type, and version 3 has none.",
    "It links to Our drivers, which is not in production and not chosen.",
    "It links to Hidden, which is not in production and not published in development.",
    "Its address belongs to another entry in production, Old one.",
    "Title has the same value in another entry in production, Same one.",
    "Teaser is empty in the version that is published in development. Publish the entry again with a value.",
    "Production does not have the content type Article yet.",
    "It uses the component Quote, which production does not have yet.",
    "This entry is deleted.",
  ]) {
    await expect(page.getByText(words).first()).toBeAttached();
  }
  await expect(page.getByRole("link", { name: "Open entry A story about weaving" }).first()).toHaveAttribute(
    "href",
    `${SITE}/content/${id(120)}?language=en`,
  );
  await expectNoProblems(page, "problems");
  await expectNothingCutOff(page, "problems");

  await page.getByRole("button", { name: "Add Quote" }).click();
  await expect(page.getByText("Too many checks. Try again in 2 minutes.")).toBeVisible();
  await page.getByRole("button", { name: "Leave out Gone" }).click();
  await expect(page.getByText("One thing has to be solved first. Nothing was changed.")).toBeVisible();
  await page.getByRole("button", { name: "Check again" }).click();
  await expect(page.getByText(/^Checked just now/)).toBeVisible();
  expect(sent[1].body.types).toEqual([id(103)]);
  expect(sent[2].body.types).toEqual([id(103)]);

  await page.getByRole("button", { name: "Choose again" }).click();
  await expect(page.getByRole("checkbox", { name: /^A story about weaving/ })).toBeChecked();
});

test("another pair of environments has other things to choose from", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${RELEASES}/new`);
  await page.getByRole("checkbox", { name: /^Article/ }).check();
  await page.getByLabel("To", { exact: true }).focus();
  await page.getByLabel("To", { exact: true }).selectOption("development");
  await expect(page).toHaveURL(/from=staging&to=development$|from=production&to=development$/);
  // Development always uses the newest types.
  await expect(page.getByRole("heading", { name: "Content types" })).toHaveCount(0);
  await expect(page.getByText("Nothing chosen yet")).toBeVisible();
  await expect(page.getByLabel("To", { exact: true })).toBeFocused();
});

test("a new project starts with all of its types", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`/projects/new-project-g7h8/environments/${id(60)}`);
  await expect(page.getByRole("heading", { name: "Nothing can be published to production yet" })).toBeVisible();
  await page.getByRole("link", { name: "Release content types" }).click();
  await expect(page.getByText("6 content types chosen")).toBeVisible();
});

test("a release says how far it is, and what stopped it", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${RELEASES}/${id(230)}`);
  await expect(page.getByRole("progressbar", { name: "Checked entries" })).toHaveAttribute("aria-valuenow", "2");
  await expect(page.getByText("You can leave this page. The release goes on without you.")).toBeVisible();

  await page.goto(RELEASES);
  await page.getByRole("link", { name: "Open Release 4" }).click();
  await expect(page.getByText("The approval of A notice to approve was withdrawn")).toBeVisible();
  await expect(page.getByText("The person who started it may no longer do this.")).toBeVisible();
  await page.getByRole("link", { name: "Start again with the same choice" }).click();
  await expect(page.getByText("4 entries chosen")).toBeVisible();
});

test("the page of an environment says which types are not released", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/environments/${id(60)}`);
  await expect(page.getByText("Types of release 3")).toBeVisible();
  await expect(page.getByText("3 content types are not released yet")).toBeVisible();
  await page.getByRole("link", { name: "See the changes" }).click();
  await expect(page).toHaveURL(`${RELEASES}/new?from=development&to=production`);
  await page.goto(`${SITE}/environments/${id(61)}`);
  await page.getByRole("link", { name: "Compare with production" }).click();
  await expect(page).toHaveURL(`${RELEASES}/new?from=development&to=production`);
});

test("publishing says when a type or a field is not released there", async ({ page }) => {
  await signInAs(page, "owner");
  await page.route("**/api/v1/**/entries?**", (route) => route.fulfill({ json: { entries: [], more: false } }));
  await page.route("**/api/v1/**/media?**", (route) => route.fulfill({ json: { media: [], more: false } }));
  const path = `${SITE}/entries/${id(120)}`;
  await page.route(`**/api/v1${path}/publish`, async (route) => {
    const { environment } = route.request().postDataJSON();
    if (environment === "staging") {
      return route.fulfill({ status: 409, json: { error: { code: "types_not_released", message: "x" } } });
    }
    await route.fulfill({ json: { missing: [], left_out: ["Teaser"], entry: {} } });
  });
  await page.route("**/api/v1/auth/csrf", (route) => route.fulfill({ json: { token: "test-token" } }));
  await page.goto(`${SITE}/content/${id(120)}`);
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  const question = page.getByRole("group", { name: /^Publish version 3/ });
  await question.getByLabel("Where").selectOption("staging");
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(question.getByText(/Staging does not have the content type Article yet/)).toBeVisible();
  await expect(question.getByRole("link", { name: "Release it to staging" })).toHaveAttribute(
    "href",
    `${RELEASES}/new?from=development&to=staging`,
  );
  await expectNoProblems(page, "type not released");
  await question.getByLabel("Where").selectOption("production");
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(page.getByText(/Production does not have the field Teaser yet, so it was left out/)).toBeVisible();
});
