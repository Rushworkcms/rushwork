import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const NEW = "/projects/new-project-g7h8";
const VIEWER = "/projects/second-project-a1b2";
const WAITING = `${SITE}/content/${id(125)}`;
const MINE = `${SITE}/content/${id(126)}`;

const PAGES = {
  [WAITING]: "A notice to approve",
  [MINE]: "My own notice",
  [`${SITE}/plans`]: "Planned",
  [`${NEW}/plans`]: "Planned",
  [`${VIEWER}/plans`]: "Planned",
  [`${SITE}/webhooks`]: "Webhooks",
  [`${NEW}/webhooks`]: "Webhooks",
  [`${SITE}/webhooks/new`]: "Add a webhook",
  [`${SITE}/webhooks/${id(200)}`]: "Build the website again",
  [`${SITE}/webhooks/${id(201)}`]: "Chat messages",
  [`${SITE}/webhooks/${id(202)}`]: /^Maximiliane/,
  [`${VIEWER}/webhooks`]: "You cannot open webhooks",
  [`${SITE}/apps`]: "Apps",
  [`${NEW}/apps`]: "Apps",
  [`${SITE}/apps/new`]: "Add an app",
  [`${SITE}/apps/${id(220)}`]: "Translation service",
  [`${SITE}/apps/${id(221)}`]: /^Maximiliane/,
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

const bodies = (sent) => sent.map(({ body }) => body);

test("a writer asks for a review instead of publishing", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${SITE}/entries/${id(126)}/review`]: [200, {}] });
  await page.goto(MINE);
  // Nobody approves what they wrote, so nobody is offered to.
  await expect(page.getByRole("button", { name: "Review", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Ask for review", exact: true }).click();
  const question = page.getByRole("group", { name: "Ask for a review of version 1 in English?" });
  await question.getByLabel("Note for the reviewer, optional").fill("Is this right?");
  await expectNoProblems(page, "ask for review");
  await question.getByRole("button", { name: "Ask for review" }).click();
  await expect(page.getByText("You asked for a review of version 1.")).toBeVisible();
  expect(bodies(sent)).toEqual([{ language: "en", number: 1, note: "Is this right?" }]);
});

test("a reviewer approves, or says what should change", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `POST ${SITE}/entries/${id(125)}/review/decision`;
  const sent = await answerApi(page, {
    [path]: [
      [409, { code: "changed_meanwhile", message: "Someone saved a newer version. Read it first." }],
      [200, {}],
    ],
  });
  await page.goto(WAITING);
  await expect(page.getByText("Is the date in the second line right?")).toBeVisible();
  await page.getByRole("button", { name: "Review", exact: true }).click();
  const question = page.getByRole("group", { name: "Review version 1 in English" });
  await expectNoProblems(page, "review question");
  await question.getByRole("button", { name: "Approve version" }).click();
  await expect(question.getByText("Someone saved a newer version. Read it first.")).toBeVisible();
  await question.getByRole("radio", { name: "It needs changes" }).check();
  await question.getByLabel("What should change?").fill("It is Tuesday.");
  await question.getByRole("button", { name: "Ask for changes" }).click();
  await expect(page.getByText("The writer sees that you want changes.")).toBeVisible();
  expect(bodies(sent)).toEqual([
    { language: "en", number: 1, decision: "approved", answer: "" },
    { language: "en", number: 1, decision: "changes_wanted", answer: "It is Tuesday." },
  ]);
});

test("without an approval, only the other environments are offered", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${SITE}/entries/${id(126)}/publish`]: [200, { missing: [] }] });
  await page.goto(MINE);
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  const question = page.getByRole("group", { name: "Publish version 1 in English?" });
  await expect(question.getByRole("option")).toHaveText(["Staging", "Development"]);
  await expect(question.getByText("Production waits for the review.", { exact: false })).toBeVisible();
  await question.getByLabel("Where").selectOption("Staging");
  await question.getByRole("button", { name: "Publish" }).click();
  await expect(page.getByText("Version 1 is published.")).toBeVisible();
  expect(bodies(sent)[0].environment).toBe("staging");
});

test("publishing is planned in the time zone of the reader", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`GET ${SITE}/entries`]: [200, { entries: [], more: false }],
    [`GET ${SITE}/media`]: [200, { media: [], more: false }],
    [`POST ${SITE}/entries/${id(120)}/plans`]: [
      [422, { code: "invalid_fields", fields: { at: "in_the_past" } }],
      [201, {}],
    ],
  });
  await page.goto(`${SITE}/content/${id(120)}`);
  await expect(page.getByRole("textbox", { name: "Body" })).toBeVisible();
  await page.getByRole("button", { name: "Publish", exact: true }).click();
  const question = page.getByRole("group", { name: "Publish version 3 in English?" });
  await question.getByRole("radio", { name: "At a time" }).check();
  await question.getByRole("button", { name: "Plan it" }).click();
  await expect(question.getByText("Choose a date and a time.")).toBeVisible();
  await question.getByLabel("Date and time").fill("2027-01-04T09:30");
  await expectNoProblems(page, "plan question");
  await question.getByRole("button", { name: "Plan it" }).click();
  await expect(question.getByText("This time has passed. Choose a later one.")).toBeVisible();
  await question.getByRole("button", { name: "Plan it" }).click();
  await expect(page.getByText("It is planned. You can cancel it until then.")).toBeVisible();
  const at = await page.evaluate(() => new Date("2027-01-04T09:30").toISOString());
  const plans = bodies(sent).filter(Boolean);
  expect(plans[1]).toEqual({ action: "publish", environment: "production", language: "en", number: 3, at });
});

test("a plan is cancelled in the list, and a failed one says why", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`DELETE ${SITE}/plans/${id(183)}`]: [204] });
  await page.goto(`${SITE}/plans`);
  const why = page.getByText("Nobody had approved the version.", { exact: false }).filter({ visible: true });
  await expect(why.first()).toBeVisible();
  await page.getByRole("button", { name: "Cancel the plan for A notice to approve" }).click();
  await page.getByRole("button", { name: "Cancel plan", exact: true }).click();
  await expect(page.getByText("The plan for A notice to approve is gone.")).toBeVisible();
  expect(sent).toHaveLength(1);
  await page.goto(`${VIEWER}/plans`);
  await expect(page.getByRole("button", { name: /plan for/ })).toHaveCount(0);
});

test("the content list shows what waits for a review", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/content`);
  await page.getByLabel("State").selectOption("Waiting for review");
  await expect(page).toHaveURL(`${SITE}/content?state=review`);
  await expect(page.getByRole("link", { name: "A notice to approve", exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "A story about weaving", exact: true })).toHaveCount(0);
});

const HOOK = { id: id(200), name: "Search", url: "https://www.example.com/hook", environment: "production", off: null };

test("a webhook is added, and its secret is shown once", async ({ page }) => {
  await signInAs(page, "owner");
  const secret = "whsec_EXAMPLE0000000000000000000000000000000000=";
  const sent = await answerApi(page, {
    [`POST ${SITE}/webhooks`]: [
      [422, { code: "invalid_fields", fields: { url: "only_https", events: "required" } }],
      [201, { webhook: HOOK, secret }],
    ],
  });
  await page.goto(`${SITE}/webhooks/new`);
  await page.getByLabel("Webhook name").fill("Search");
  await page.getByLabel("Address", { exact: true }).fill("http://www.example.com/hook");
  for (const name of [/An entry is published/, /An entry is taken offline/]) {
    await page.getByRole("checkbox", { name }).uncheck();
  }
  await page.getByRole("button", { name: "Add webhook" }).click();
  await expect(page.getByText("The address must start with https://.")).toBeVisible();
  await expect(page.getByText("Choose at least one event.")).toBeVisible();
  await expectNoProblems(page, "webhook with problems");
  await page.getByLabel("Address", { exact: true }).fill("https://www.example.com/hook");
  await page.getByRole("checkbox", { name: /An entry is published/ }).check();
  await page.getByRole("button", { name: "Add webhook" }).click();
  await expect(page.getByRole("heading", { name: "Copy your signing secret now" })).toBeVisible();
  await expect(page.getByText(secret, { exact: true })).toBeVisible();
  await expectNothingCutOff(page, "shown secret");
  await page.getByRole("button", { name: "I saved the secret" }).click();
  await expect(page).toHaveURL(`${SITE}/webhooks/${id(200)}`);
  await expect(page.getByText(secret)).toHaveCount(0);
  expect(bodies(sent)[1]).toEqual({
    name: "Search",
    url: "https://www.example.com/hook",
    environment: "production",
    events: ["entry.published"],
  });
});

test("messages are read, sent again and tested", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/webhooks/${id(200)}`;
  const sent = await answerApi(page, {
    [`POST ${path}/test`]: [202, {}],
    [`POST ${SITE}/webhook-messages/${id(211)}/again`]: [202, {}],
    [`PATCH ${path}`]: [200, {}],
  });
  await page.goto(path);
  await page.getByRole("button", { name: "Send test message" }).click();
  await expect(page.getByText("A test message is on its way. It appears below.")).toBeVisible();
  await page.getByRole("button", { name: "Show An entry is published" }).click();
  await expect(page.getByRole("region", { name: "Body of the message" })).toContainText('"number": 3');
  await expectNoProblems(page, "open message");
  await expectNothingCutOff(page, "open message");
  await page.getByRole("button", { name: "Send again" }).click();
  await expect(page.getByText("The message is on its way again.")).toBeVisible();
  await page.getByRole("button", { name: "Switch off" }).click();
  await expect(page.getByText("Build the website again is off.")).toBeVisible();
  expect(sent.at(-1).body).toEqual({
    name: "Build the website again",
    url: "https://www.example.com/api/rushwork",
    environment: "production",
    events: ["entry.published", "entry.unpublished"],
    on: false,
  });
});

test("an old check leads to the password page before a new secret", async ({ page }) => {
  await signInAs(page, "late");
  const path = `${SITE}/webhooks/${id(200)}`;
  await answerApi(page, { [`POST ${path}/new-secret`]: [403, { code: "step_up_required" }] });
  await page.goto(path);
  await page.getByRole("button", { name: "New secret" }).click();
  await page.getByRole("button", { name: "Make new secret" }).click();
  await expect(page).toHaveURL(/\/account\/security\/confirm\?at=.*ask%3Dsecret/);
});

test("an old check leads to the password page before a new address", async ({ page }) => {
  await signInAs(page, "late");
  const path = `${SITE}/webhooks/${id(200)}`;
  await answerApi(page, { [`PATCH ${path}`]: [403, { code: "step_up_required" }] });
  await page.goto(path);
  await page.getByLabel("Address", { exact: true }).fill("https://other.example.com/");
  await page.getByRole("button", { name: "Save webhook" }).click();
  await expect(page).toHaveURL(`/account/security/confirm?at=${encodeURIComponent(path)}`);
  await expect(page.getByLabel("Password", { exact: true })).toBeVisible();
});

test("an app gets chosen permissions, and its token is shown once", async ({ page }) => {
  await signInAs(page, "owner");
  const token = "rw_app_EXAMPLETOKEN000000000000000000000000";
  const app = { id: id(220), name: "Import", permissions: ["project.read", "content.create"] };
  const sent = await answerApi(page, {
    [`POST ${SITE}/apps`]: [
      [409, { code: "too_many", message: "A project can have at most 50 apps." }],
      [201, { app, token }],
    ],
  });
  await page.goto(`${SITE}/apps/new`);
  for (const name of [/Approve content in review/, /Invite people/, /Create, limit, replace and revoke API keys/]) {
    await expect(page.getByRole("checkbox", { name })).toHaveCount(0);
  }
  await page.getByLabel("App name").fill("Import");
  await page.getByRole("checkbox", { name: /Write new content/ }).check();
  await expect(page.getByRole("checkbox", { name: "Development" })).toBeChecked();
  await page.getByRole("checkbox", { name: /^Production/ }).check();
  await page.getByRole("button", { name: "Add app" }).click();
  await expect(page.getByText("A project can have at most 50 apps.")).toBeVisible();
  await page.getByRole("button", { name: "Add app" }).click();
  await expect(page.getByRole("heading", { name: "Copy the token now" })).toBeVisible();
  await expect(page.getByText(token, { exact: true })).toBeVisible();
  await expectNothingCutOff(page, "shown token");
  await page.getByRole("button", { name: "I saved the token" }).click();
  await expect(page).toHaveURL(`${SITE}/apps`);
  await page.goBack();
  await expect(page.getByText(token)).toHaveCount(0);
  expect(bodies(sent)[1]).toEqual({
    name: "Import",
    description: "",
    permissions: ["project.read", "content.create"],
    environments: ["development", "production"],
  });
});

test("an app that can do more than you keeps its token", async ({ page }) => {
  await signInAs(page, "owner");
  const message = "This app can do more than your role allows, so someone with those permissions must do it.";
  await answerApi(page, {
    [`POST ${SITE}/apps/${id(220)}/new-token`]: [409, { code: "more_than_you", message }],
    [`DELETE ${SITE}/apps/${id(220)}`]: [204],
  });
  await page.goto(`${SITE}/apps/${id(220)}`);
  await page.getByRole("button", { name: "New token" }).click();
  await page.getByRole("button", { name: "Make new token" }).click();
  await expect(page.getByText(message)).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("button", { name: "Remove app" }).click();
  await page.getByRole("button", { name: "Remove app" }).click();
  await expect(page).toHaveURL(`${SITE}/apps`);
  await expect(page.getByText("Translation service is removed.")).toBeVisible();
});

test("a type can ask for a review", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`PATCH ${SITE}/types/${id(105)}`]: [200, {}] });
  await page.goto(`${SITE}/types/notice/settings`);
  const box = page.getByRole("checkbox", { name: /Needs a review/ });
  await expect(box).toBeChecked();
  await box.uncheck();
  await page.getByRole("button", { name: "Save details" }).click();
  await expect(page.getByText("Notice is saved.")).toBeVisible();
  expect(sent[0].body.needs_review).toBe(false);
});

test("a double click opens the question and does not answer it", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`DELETE ${SITE}/apps/${id(220)}`]: [204],
  });
  await page.goto(`${SITE}/apps/${id(220)}`);
  await page.getByRole("button", { name: "Remove app" }).dblclick();
  const question = page.getByRole("group", { name: /^Remove / });
  await expect(question).toBeVisible();
  // Long enough for a request that should not be sent.
  await page.waitForTimeout(500);
  expect(sent).toEqual([]);
  await expect(question).toBeVisible();
  await question.getByRole("button", { name: "Remove app" }).click();
  await expect(page).toHaveURL(`${SITE}/apps`);
  expect(sent).toHaveLength(1);
});
