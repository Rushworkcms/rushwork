import { expect } from "@playwright/test";

import {
  answerApi,
  CENTERED,
  DOWN,
  expectNoProblems,
  expectNothingCutOff,
  NEW,
  signInAs,
  test,
  watchForProblems,
} from "./helpers.js";

const PASSWORD = "velvet anchor tumbles north";
const heading = (page, name) => page.getByRole("heading", { level: 1, name });
const alert = (page) => page.getByRole("main").getByRole("alert");

async function signIn(page) {
  await page.getByLabel("Email").fill("you@example.com");
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
}

test("without a session every Studio page asks for a sign-in and comes back to it", async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto("/account/security");
  await expect(page).toHaveURL(/\/sign-in\?next=%2Faccount%2Fsecurity$/);
  const sent = await answerApi(page, { "POST /auth/login": [200, {}] });
  await signInAs(page, "owner");
  await signIn(page);
  await expect(page).toHaveURL(/\/account\/security$/);
  expect(sent).toEqual([
    { path: "/auth/login", body: { email: "you@example.com", password: PASSWORD }, token: "test-token" },
  ]);
  expect(problems).toEqual([]);
});

for (const next of [
  "https://evil.example",
  "//evil.example",
  "/\\evil.example",
  "javascript:alert(1)",
  "/\t/evil.example",
]) {
  test(`signing in never leads to another site: ${JSON.stringify(next)}`, async ({ page }) => {
    await page.goto(`/sign-in?next=${encodeURIComponent(next)}`);
    await answerApi(page, { "POST /auth/login": [200, {}] });
    await signInAs(page, "owner");
    await signIn(page);
    await expect(page).toHaveURL("http://127.0.0.1:3100/projects");
  });
}

test("a session that ended says so first", async ({ page }) => {
  await signInAs(page, "ended");
  await page.goto("/account/profile");
  await expect(heading(page, "You were signed out")).toBeVisible();
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(heading(page, "Sign in")).toBeFocused();
});

test("a wrong password keeps what was typed and shows the way out", async ({ page }) => {
  await answerApi(page, {
    "POST /auth/login": [
      [401, { code: "sign_in_failed" }],
      [429, { code: "too_many", retry_after_seconds: 700 }],
      [429, { code: "too_many", retry_after_seconds: 30 }],
      [0],
      [500, { code: "internal" }],
    ],
  });
  await page.goto("/sign-in");
  await signIn(page);
  await expect(alert(page)).toContainText("Email or password is incorrect.");
  await expect(alert(page).getByRole("link", { name: "reset your password" })).toHaveAttribute(
    "href",
    "/forgot-password",
  );
  await expect(page.getByLabel("Email")).toHaveValue("you@example.com");
  await expect(page.getByLabel("Password", { exact: true })).toHaveValue(PASSWORD);
  const button = page.getByRole("button", { name: "Sign in", exact: true });
  for (const words of [
    "Too many sign-ins from your network. Try again in 12 minutes.",
    "Try again in 1 minute.",
    "The server did not answer.",
    "give your administrator this number: test-request",
  ]) {
    await button.click();
    await expect(alert(page)).toContainText(words);
  }
});

test("the button waits, keeps its size and sends only once", async ({ page }) => {
  let calls = 0;
  let finish;
  await answerApi(page);
  await page.route("**/auth/login", async (route) => {
    calls += 1;
    await new Promise((resolve) => (finish = resolve));
    await route.fulfill({ status: 401, json: { error: { code: "sign_in_failed" } } });
  });
  await page.goto("/sign-in");
  const button = page.locator("button[type=submit]");
  const before = await button.boundingBox();
  await signIn(page);
  await expect(button).toHaveAccessibleName("Signing in...");
  await expect(button).toBeFocused();
  expect(await button.boundingBox()).toEqual(before);
  await button.click({ force: true });
  await page.getByLabel("Email").press("Enter");
  await expect.poll(() => calls).toBe(1);
  finish();
  await expect(alert(page)).toBeVisible();
  await expect(button).toHaveAccessibleName("Sign in");
  expect(calls).toBe(1);
});

test("a token from before the sign-in is replaced once", async ({ page }) => {
  const sent = await answerApi(page, {
    "POST /auth/login": [
      [403, { code: "csrf_failed" }],
      [401, { code: "sign_in_failed" }],
    ],
  });
  await page.goto("/sign-in");
  await signIn(page);
  await expect(alert(page)).toContainText("incorrect");
  expect(sent).toHaveLength(2);
});

test("registering shows each problem at its field, then the next step", async ({ page }) => {
  const sent = await answerApi(page, {
    "POST /auth/register": [
      [422, { code: "invalid_fields", fields: { email: "invalid_email", password: "too_short" } }],
      [422, { code: "invalid_fields", fields: { password: "leaked" } }],
      [202, { mail_is_slow: false }],
    ],
    "POST /auth/email/resend-verification": [
      [202, { mail_is_slow: false }],
      [202, { mail_is_slow: true }],
    ],
  });
  await page.goto("/sign-in");
  await page.getByRole("link", { name: "Create an account" }).click();
  await expect(heading(page, "Create your account")).toBeVisible();
  await expect(page.getByText("At least 15 characters.")).toBeVisible();
  const create = page.getByRole("button", { name: "Create account" });
  await create.click();
  await expect(alert(page)).toHaveText("Two things need fixing");
  await expect(page.locator("[data-summary]")).toBeFocused();
  await page.getByRole("link", { name: "Enter a full email address" }).click();
  await expect(page.getByLabel("Email")).toBeFocused();
  await expect(page.getByLabel("Email")).toHaveAccessibleDescription(/such as name@example.com/);

  await page.getByLabel("Name", { exact: true }).fill("Your Name");
  await page.getByLabel("Email").fill(" you@example.com ");
  await create.click();
  const password = page.getByLabel("Password", { exact: true });
  await expect(password).toBeFocused();
  await expect(password).toHaveAttribute("aria-invalid", "true");
  await expect(password).toHaveAttribute("autocomplete", "new-password");
  await password.fill(PASSWORD);
  await create.click();
  await expect(heading(page, "Check your email")).toBeFocused();
  await expect(page.getByText("We sent a message to you@example.com.")).toBeVisible();
  await page.getByRole("button", { name: "Send it again" }).click();
  await expect(page.getByText("Sent again. Only the newest link works.")).toBeVisible();
  expect(sent.at(-1).body).toEqual({ email: "you@example.com" });
  await page.getByRole("button", { name: "Send it again" }).click();
  await expect(page.getByText("Email from this installation is slow right now.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Send it again" })).toHaveCount(0);
});

test("a password can be shown and hidden", async ({ page }) => {
  await page.goto("/sign-in");
  const password = page.getByLabel("Password", { exact: true });
  await password.fill(PASSWORD);
  await expect(password).toHaveAttribute("type", "password");
  const show = page.getByRole("button", { name: "Show password" });
  await show.click();
  await expect(password).toHaveAttribute("type", "text");
  await expect(password).toHaveValue(PASSWORD);
  await expect(show).toHaveAttribute("aria-pressed", "true");
});

test("a forgotten password: ask, open the link, choose a new one", async ({ page }) => {
  const sent = await answerApi(page, {
    "POST /auth/password/forgot": [202, { mail_is_slow: false }],
    "POST /auth/password/reset": [[422, { code: "invalid_fields", fields: { password: "too_common" } }], [204]],
  });
  await page.goto("/forgot-password");
  await page.getByLabel("Email").fill("you@example.com");
  await page.getByRole("button", { name: "Send reset link" }).click();
  await expect(page.getByText("If an account uses you@example.com, a reset link is on its way.")).toBeVisible();

  await page.goto("/reset-password#the-token");
  await page.getByLabel("New password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Save new password" }).click();
  await expect(page.getByText("This password is easy to guess.")).toBeVisible();
  await page.getByRole("button", { name: "Save new password" }).click();
  await expect(heading(page, "Your password is changed")).toBeFocused();
  await expect(page).toHaveURL("http://127.0.0.1:3100/reset-password");
  expect(sent.at(-1).body).toEqual({ token: "the-token", password: PASSWORD });
});

const LINKS = [
  ["/confirm-email", "Confirm your email", "Confirm email", "POST /auth/email/verify", "Your account is ready"],
  [
    "/reset-password",
    "Choose a new password",
    "Save new password",
    "POST /auth/password/reset",
    "Your password is changed",
  ],
  [
    "/change-email",
    "Use your new email?",
    "Use this address",
    "POST /auth/email/change/confirm",
    "Your email is changed",
  ],
  [
    "/stop-email-change",
    "Stop the email change?",
    "Stop the change",
    "POST /auth/email/change/stop",
    "The change is stopped",
  ],
];

for (const [path, title, button, call, done] of LINKS) {
  test(`the link to ${path} does nothing by itself, works once and says when it is too old`, async ({ page }) => {
    const sent = await answerApi(page, { [call]: [[204], [410, { code: "link_invalid" }], [204]] });
    // The second link is pasted into the same tab, which does not load the page again.
    for (const [token, result] of [
      ["the-token", done],
      ["older-token", "This link no longer works"],
      ["newer-token", done],
    ]) {
      await page.goto(`${path}#${token}`);
      await expect(heading(page, title)).toBeVisible();
      const count = sent.length;
      const password = page.locator("input[name=password]");
      if (await password.count()) await password.fill(PASSWORD);
      expect(sent).toHaveLength(count);
      await page.getByRole("button", { name: button }).click();
      await expect(heading(page, result)).toBeFocused();
      expect(sent.at(-1).body.token).toBe(token);
    }
  });
}

test("first setup creates the owner once", async ({ page }) => {
  const sent = await answerApi(page, {
    "POST /setup": [
      [403, { code: "setup_code_invalid" }],
      [201, {}],
    ],
  });
  await page.goto(`${NEW}/sign-in`);
  await expect(page).toHaveURL(`${NEW}/setup`);
  await page.getByLabel("Setup code", { exact: true }).fill("ABCD");
  await page.getByLabel("Name", { exact: true }).fill("Your Name");
  await page.getByLabel("Email").fill("you@example.com");
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Create owner account" }).click();
  await expect(alert(page)).toContainText("This setup code is not right");
  await signInAs(page, "owner");
  await page.getByRole("button", { name: "Create owner account" }).click();
  await expect(page).toHaveURL(`${NEW}/projects`);
  expect(sent.at(-1).body).toEqual({
    setup_code: "ABCD",
    name: "Your Name",
    email: "you@example.com",
    password: PASSWORD,
  });
  expect((await page.goto("/setup")).status()).toBe(404);
});

test("closed registration, the centered layout and a server that is down", async ({ page }) => {
  await page.goto(`${CENTERED}/sign-in`);
  await expect(heading(page, "Sign in")).toBeVisible();
  await expect(page.getByText("New here?")).toHaveCount(0);
  await page.goto(`${CENTERED}/register`);
  await expect(heading(page, "You need an invitation")).toBeVisible();
  await page.goto(`${DOWN}/sign-in`);
  await expect(heading(page, "Rushwork is not available")).toBeVisible();
  await expect(page.getByText("test-request")).toBeVisible();
  await signInAs(page, "down");
  await page.goto("/status");
  await expect(heading(page, "Rushwork is not available")).toBeVisible();
});

test("a form sent before the page is ready puts nothing into the address", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto("http://127.0.0.1:3100/sign-in");
  await signIn(page);
  await page.waitForLoadState();
  expect(page.url()).not.toContain("velvet");
  expect(page.url()).not.toContain("example.com");
  await context.close();
});

const PAGES = [
  "/sign-in",
  "/sign-in?problem=not_connected&provider=google",
  "/register",
  "/forgot-password",
  ...LINKS.map(([path]) => path),
  `${CENTERED}/sign-in`,
  `${CENTERED}/register`,
  `${NEW}/setup`,
  `${DOWN}/sign-in`,
];

for (const theme of ["dark", "light"]) {
  for (const path of PAGES) {
    test(`${path} is accessible and fits, ${theme}`, async ({ page }) => {
      await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
      await page.goto(path);
      await expectNoProblems(page, path);
      await expectNothingCutOff(page, path);
    });
  }

  test(`a form with several problems is accessible and fits, ${theme}`, async ({ page }) => {
    await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
    const fields = { name: "required", email: "invalid_email", password: "too_short" };
    await answerApi(page, { "POST /auth/register": [422, { code: "invalid_fields", fields }] });
    await page.goto("/register");
    await page.getByRole("button", { name: "Create account" }).click();
    await expect(alert(page)).toHaveText("Three things need fixing");
    await expectNoProblems(page, "/register with problems");
    await expectNothingCutOff(page, "/register with problems");
  });
}
