import { expect } from "@playwright/test";

import {
  answerApi,
  expectNoProblems,
  expectNothingCutOff,
  openMenuOnPhone,
  signInAs,
  test,
  watchForProblems,
} from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const READER = "/projects/second-project-a1b2";
const PASS = `POST ${SITE}/explorer/pass`;
const SECRET = "rw_exp_EXAMPLEPASS000000000000000000000000";
const pass = (minutes = 10, pass = SECRET) => [
  201,
  { pass, ends_at: new Date(Date.now() + minutes * 60_000).toISOString() },
];

const PAGES = [
  `${SITE}/api`,
  "/projects/new-project-g7h8/api",
  `${READER}/api`,
  `${SITE}/explorer`,
  `${SITE}/explorer?address=key`,
  `${SITE}/explorer?address=file`,
  "/projects/new-project-g7h8/explorer",
  "/projects/third-project-c3d4/explorer",
];

for (const path of PAGES) {
  test(`${path} is accessible, fits and has no errors`, async ({ page }) => {
    const problems = watchForProblems(page);
    await signInAs(page, "owner");
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("API");
    await expectNothingCutOff(page, path);
    for (const theme of ["dark", "light"]) {
      await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
      await expectNoProblems(page, `${path} ${theme}`);
    }
    expect(problems).toEqual([]);
  });
}

/** Answers what the explorer asks, and keeps what it sent. */
async function answerDelivery(page, ...answers) {
  const asked = [];
  await page.route("**/delivery/v1/**", async (route) => {
    const request = route.request();
    asked.push({
      address: request.url().replace("http://127.0.0.1:3100", ""),
      key: await request.headerValue("authorization"),
    });
    const [status, json] = answers.length > 1 ? answers.shift() : answers[0];
    await route.fulfill({ status, json, headers: { "x-request-id": "test-request-7" } });
  });
  return asked;
}

test("the parts of the API are one entry of the navigation", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(SITE);
  await openMenuOnPhone(page);
  const main = page.getByRole("navigation", { name: "Main" }).filter({ visible: true });
  await main.getByRole("link", { name: "API", exact: true }).click();
  await expect(page).toHaveURL(`${SITE}/api`);
  await expect(page.getByText("http://127.0.0.1:3100/delivery/v1", { exact: true })).toBeVisible();
  await expect(page.getByText("1 secret and 1 public.")).toBeVisible();
  const parts = page.getByRole("navigation", { name: "API" });
  for (const [name, path] of [
    ["Keys", "keys"],
    ["Explorer", "explorer"],
    ["Settings", "api"],
  ]) {
    await parts.getByRole("link", { name }).click();
    await expect(page).toHaveURL(`${SITE}/${path}`);
    await expect(parts.getByRole("link", { name })).toHaveAttribute("aria-current", "page");
    await openMenuOnPhone(page);
    await expect(main.getByRole("link", { name: "API", exact: true })).toHaveAttribute("aria-current", "page");
    await openMenuOnPhone(page);
  }
});

test("someone who may only read content sees neither keys nor websites", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${READER}/api`);
  const parts = page.getByRole("navigation", { name: "API" }).getByRole("link");
  await expect(parts).toHaveText(["Settings", "Explorer"]);
  await expect(page.getByRole("link", { name: /^Open (keys|websites)$/ })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Open explorer" })).toBeVisible();
});

test("the description of the API is a file that everyone can read", async ({ page }) => {
  const answer = await page.request.get("/docs/openapi.json");
  expect(answer.headers()["content-type"]).toContain("application/json");
  expect((await answer.json()).paths).toHaveProperty("/delivery/v1/content/{type}");
});

test("the limits of a key are saved, and a wrong line is named", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${SITE}/keys/${id(50)}`;
  const saved = { per_minute: 1200, networks: ["203.0.113.0/24", "2001:db8::/32"] };
  const sent = await answerApi(page, {
    [`PATCH ${path}`]: [
      [422, { code: "invalid_fields", fields: { networks: "invalid_network" } }],
      [409, { code: "key_ended", message: "This key no longer works. Create another one." }],
      [200, saved],
      [200, { per_minute: 1200, networks: [] }],
      [403, { code: "step_up_required" }],
    ],
  });
  await page.goto(path);
  await expect(page.getByText("From 1 to 6,000, the limit of this project.")).toBeVisible();
  const number = page.getByLabel("Requests a minute");
  const networks = page.getByLabel("Allowed networks, optional");
  const save = page.getByRole("button", { name: "Save limits" });
  await expect(networks).toHaveValue("203.0.113.0/24");

  for (const wrong of ["0", "6001", "ten", "1,5", ""]) {
    await number.fill(wrong);
    await save.click();
    await expect(page.getByText("Enter a whole number from 1 to 6,000.")).toBeVisible();
    await expect(number).toBeFocused();
  }
  await number.fill("1,200");
  for (const [line, words] of [
    ["203.0.113.300", "Line 2 is no address: 203.0.113.300. Each part goes from 0 to 255."],
    ["www.example.com", "Line 2 is no address: www.example.com. It looks like 203.0.113.7,"],
    ["203.0.113.0/33", "Line 2 is no network: 203.0.113.0/33. The number after the slash goes from 1 to 32."],
    ["2001:db8::/129", "Line 2 is no network: 2001:db8::/129. The number after the slash goes from 1 to 128."],
    ["::/0", "Line 2 stands for every address: ::/0. Leave the field empty for that."],
  ]) {
    await networks.fill(`203.0.113.0/24\n${line}`);
    await save.click();
    await expect(page.getByText(words)).toBeVisible();
    await expect(networks).toBeFocused();
  }
  await expectNoProblems(page, "wrong network");
  await expectNothingCutOff(page, "wrong network");
  await networks.fill(Array.from({ length: 21 }, (_, index) => `203.0.113.${index}`).join("\n"));
  await save.click();
  await expect(page.getByText("Use at most 20 lines.")).toBeVisible();
  expect(sent).toEqual([]);

  await networks.fill("\n 203.0.113.0/24 \n\n2001:db8::/32\n");
  await save.click();
  await expect(page.getByText("One line is no address or network.")).toBeVisible();
  await save.click();
  await expect(page.getByText("This key no longer works. Create another one.")).toBeVisible();
  await save.click();
  await expect(page.getByText("Saved. Requests from other networks are refused from now on.")).toBeVisible();
  await networks.fill("");
  await save.click();
  await expect(page.getByText("Saved. The key can send 1,200 requests a minute from now on.")).toBeVisible();
  expect(sent[2].body).toEqual(saved);
  expect(sent[3].body).toEqual({ per_minute: 1200, networks: [] });
  await save.click();
  await expect(page).toHaveURL(`/account/security/confirm?at=${encodeURIComponent(path)}`);
});

test("a public key has no networks", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/keys/${id(51)}`);
  await expect(page.getByLabel("Requests a minute")).toHaveValue("600");
  await expect(page.getByLabel("Allowed networks, optional")).toHaveCount(0);
  await page.goto(`${SITE}/keys/new`);
  await expect(page.getByLabel("Allowed networks, optional")).toBeVisible();
  await page.getByRole("radio", { name: "Public" }).check();
  await expect(page.getByLabel("Allowed networks, optional")).toHaveCount(0);
});

test("whoever does not confirm comes back to the keys", async ({ page }) => {
  await signInAs(page, "late");
  await page.goto(`/account/security/confirm?at=${encodeURIComponent(`${SITE}/keys/new`)}`);
  await expect(page.getByRole("link", { name: "Cancel" })).toHaveAttribute("href", `${SITE}/keys`);
  await page.getByRole("link", { name: "Back without a change" }).click();
  await expect(page).toHaveURL(`${SITE}/keys`);
});

test("the explorer sends a request without anyone seeing a key", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [PASS]: pass() });
  const asked = await answerDelivery(page, [200, { entries: [], page: 1, per_page: 2, total: 0 }]);
  await page.goto(`${SITE}/explorer`);
  await expect(page.getByText("Nothing was sent yet.")).toBeVisible();
  expect(sent).toEqual([]);
  await expect(page.getByLabel("Content type").getByRole("option")).toHaveText(["Article", "Empty type", "Notice"]);
  await page.getByLabel("Fields, optional").fill("title,address");
  await page.getByLabel("Order, optional").fill("-day");
  await page.getByLabel("Entries on a page, 1 to 100").fill("2");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(page.getByText("200, the request worked")).toBeVisible();
  await expect(page.getByText("test-request-7")).toBeVisible();
  await expect(page.getByText(/^\d+ ms$/)).toBeVisible();
  await expect(page.getByRole("group", { name: "Answer of the server" })).toContainText('"per_page": 2');
  const address = "/delivery/v1/content/article?fields=title,address&sort=-day&per_page=2";
  await expect(
    page.getByText(`curl "http://127.0.0.1:3100${address}" --header "Authorization: Bearer $RUSHWORK_KEY"`),
  ).toBeVisible();
  await expectNoProblems(page, "answer");
  await expectNothingCutOff(page, "answer");

  await page.getByLabel("Language").selectOption("de");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect.poll(() => asked.length).toBe(2);
  expect(asked[0]).toEqual({ address, key: `Bearer ${SECRET}` });
  expect(asked[1].address).toBe("/delivery/v1/content/article?language=de&fields=title,address&sort=-day&per_page=2");
  // One pass is enough, and it is nowhere to be found.
  expect(sent.map(({ body }) => body)).toEqual([{ environment: "production" }]);
  const kept = await page.evaluate(() =>
    JSON.stringify([
      { ...localStorage },
      { ...sessionStorage },
      document.cookie,
      location.href,
      document.body.innerHTML,
    ]),
  );
  expect(kept).not.toContain("rw_exp_");
  expect(problems).toEqual([]);
});

test("a wrong parameter is named at its field and in the answer", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [PASS]: pass() });
  const wrong = (fields) => [422, { error: { code: "invalid_fields", message: "Some fields.", fields } }];
  await answerDelivery(
    page,
    wrong({ fields: "unknown_field" }),
    wrong({ sort: "unknown_field" }),
    wrong({ per_page: "out_of_range" }),
    [404, { error: { code: "not_found" } }],
    [429, { error: { code: "too_many", retry_after_seconds: 12 } }],
    [500, { error: { code: "internal" } }],
  );
  await page.goto(`${SITE}/explorer`);
  const button = page.getByRole("button", { name: "Send request" });
  await page.getByLabel("Content type").selectOption("notice");
  const fields = page.getByLabel("Fields, optional");
  await fields.fill("title, headline");
  await button.click();
  await expect(page.getByText("422, a parameter is wrong")).toBeVisible();
  await expect(page.getByText("Notice has no field called headline.", { exact: true })).toBeVisible();
  await expect(page.getByText("Notice has no field called headline. It has title and size.")).toBeVisible();
  await expect(fields).toBeFocused();
  await expect(page.getByText("The same from your own program")).toHaveCount(0);
  await expectNoProblems(page, "wrong parameter");
  await page.getByLabel("Order, optional").fill("-title");
  await button.click();
  await expect(page.getByText("Notice has no order by title.", { exact: true })).toBeVisible();
  await button.click();
  await expect(page.getByText("Enter a whole number from 1 to 100.").first()).toBeVisible();
  await button.click();
  await expect(page.getByText("404, not found")).toBeVisible();
  await expect(page.getByText("There is no such content type")).toHaveCount(2);
  await button.click();
  await expect(page.getByText("Try again in 12 seconds.")).toBeVisible();
  await button.click();
  await expect(page.getByText("500, the request did not work")).toBeVisible();
});

test("a pass that ended is renewed once, and a lost right is explained", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [PASS]: [pass(0.2), pass(10, "rw_exp_SECOND"), [403, { code: "permission_denied" }]],
  });
  const refused = [401, { error: { code: "key_invalid" } }];
  const good = [200, { languages: [] }];
  const asked = await answerDelivery(page, good, good, refused, good);
  await page.goto(`${SITE}/explorer?address=languages`);
  const button = page.getByRole("button", { name: "Send request" });
  await button.click();
  await expect.poll(() => asked.length).toBe(1);
  // The first pass has only seconds left, so it is not used again.
  await button.click();
  await expect.poll(() => asked.length).toBe(2);
  expect(asked.map(({ key }) => key)).toEqual([`Bearer ${SECRET}`, "Bearer rw_exp_SECOND"]);
  await button.click();
  await expect(page.getByText(/Your role in this project does not allow this/)).toBeVisible();
  expect(asked).toHaveLength(3);
  expect(sent).toHaveLength(3);
});

test("each address has its own parameters, and an address of its own", async ({ page, isMobile }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [PASS]: pass() });
  const asked = await answerDelivery(page, [200, {}]);
  await page.goto(`${SITE}/explorer`);
  await page.getByLabel("Fields, optional").fill("title");
  if (isMobile)
    await page.getByLabel("Address", { exact: true }).selectOption({ label: "One entry: GET /content/{type}/{entry}" });
  else await page.getByRole("link", { name: /^One entry/ }).click();
  await expect(page).toHaveURL(`${SITE}/explorer?address=entry`);
  await expect(page.getByLabel("Fields, optional")).toHaveValue("");
  await expect(page.getByLabel(/^Entries on a page/)).toHaveCount(0);
  const button = page.getByRole("button", { name: "Send request" });
  await button.click();
  await expect(page.getByText("Type the address or the ID of an entry.")).toBeVisible();
  expect(asked).toEqual([]);
  await page.getByLabel("Address or ID of the entry").fill("../../key?a=$(b)!");
  const path = "/delivery/v1/content/article/..%2F..%2Fkey%3Fa%3D%24(b)%21";
  await expect(page.getByRole("heading", { name: `GET ${path}` })).toBeVisible();
  await button.click();
  await expect.poll(() => asked.map(({ address }) => address)).toEqual([path]);

  await page.goto(`${SITE}/explorer?address=single`);
  await expect(page.getByLabel("Content type").getByRole("option")).toHaveText(["Settings"]);
  await page.goto("/projects/third-project-c3d4/explorer");
  await expect(page.getByText("This project is archived, so it answers nothing.")).toBeVisible();
  await expect(button).toHaveCount(0);
  await page.goto("/projects/new-project-g7h8/explorer");
  await expect(page.getByText(/^No content type of this kind is released to production yet/)).toBeVisible();
});
