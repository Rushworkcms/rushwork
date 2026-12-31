import { expect } from "@playwright/test";

import {
  answerApi,
  CENTERED,
  expectNoProblems,
  expectNothingCutOff,
  signInAs,
  test,
  watchForProblems,
} from "./helpers.js";

const APP = {
  key: "JBSW Y3DP EHPK 3PXP JBSW Y3DP EHPK 3PXP",
  picture: "M0 0h7v1h-7zM9 0h2v1h-2zM0 1h1v6h-1zM6 1h1v6h-1zM12 3h9v2h-9zM3 12h20v3h-20z",
  picture_size: 45,
};
const CODES = Array.from({ length: 10 }, (_, index) => `ABCD-EFGH-JKLM-NPQR-STUV-WXY${index}`);
const WRONG = [422, { code: "code_invalid" }];
const OVER = [410, { code: "attempt_over" }];
const TOO_LATE = [403, { code: "step_up_required" }];
const SETUP = "POST /auth/mfa/totp/setup";
const CONFIRM = "POST /auth/mfa/totp/confirm";

const heading = (page, name) => page.getByRole("heading", { level: 1, name });
const alert = (page) => page.getByRole("main").getByRole("alert");
const code = (page) => page.getByLabel("6-digit code", { exact: true });
const button = (page, name) => page.getByRole("button", { name, exact: true });

async function passwordStep(page, address = "/sign-in?next=/account/devices") {
  await page.goto(address);
  await page.getByLabel("Email").fill("you@example.com");
  await page.getByLabel("Password", { exact: true }).fill("velvet anchor tumbles north");
  await button(page, "Sign in").click();
}

test("signing in asks for the code and then goes on", async ({ page }) => {
  const problems = watchForProblems(page);
  const sent = await answerApi(page, {
    "POST /auth/login": [200, { code_needed: true }],
    "POST /auth/mfa/totp/verify": [WRONG, [200, {}]],
  });
  await passwordStep(page);
  await expect(heading(page, "Enter your code")).toBeVisible();
  await expect(code(page)).toBeFocused();
  await expect(code(page)).toHaveAttribute("autocomplete", "one-time-code");
  await code(page).fill("12");
  await button(page, "Continue").click();
  await expect(code(page)).toHaveAccessibleDescription("Type all 6 digits.");
  expect(sent).toHaveLength(1);
  // The way apps show it.
  await code(page).fill("123 456");
  await expect(code(page)).toHaveValue("123456");
  await page.keyboard.press("Enter");
  await expect(code(page)).toHaveAccessibleDescription(/This code is not right/);
  await expect(code(page)).toBeFocused();
  expect(problems.filter((text) => !text.includes("422"))).toEqual([]);
  await signInAs(page, "owner");
  await button(page, "Continue").click();
  await expect(page).toHaveURL("http://127.0.0.1:3100/account/devices");
  expect(sent.at(-1).body).toEqual({ code: "123456" });
});

test("a recovery code works too, and an attempt can end", async ({ page }) => {
  const sent = await answerApi(page, {
    "POST /auth/login": [200, { code_needed: true }],
    "POST /auth/mfa/recovery-codes/verify": [WRONG, OVER],
  });
  await passwordStep(page);
  await button(page, "Use a recovery code").click();
  const field = page.getByLabel("Recovery code", { exact: true });
  await expect(heading(page, "Use a recovery code")).toBeVisible();
  await expect(field).toBeFocused();
  await button(page, "Continue").click();
  await expect(field).toHaveAccessibleDescription("Type one of your codes.");
  await field.fill(CODES[0]);
  await button(page, "Continue").click();
  await expect(field).toHaveAccessibleDescription(/or it was used before/);
  await button(page, "Continue").click();
  await expect(heading(page, "Sign in again")).toBeFocused();
  expect(sent.at(-1).body).toEqual({ code: CODES[0] });
  await button(page, "Back to sign in").click();
  await expect(heading(page, "Sign in")).toBeFocused();
});

test("the second step can be left, and says when to wait", async ({ page }) => {
  await answerApi(page, {
    "POST /auth/login": [200, { code_needed: true }],
    "POST /auth/mfa/totp/verify": [429, { code: "too_many", retry_after_seconds: 100 }],
  });
  await passwordStep(page);
  await code(page).fill("123456");
  await button(page, "Continue").click();
  await expect(alert(page)).toHaveText("Too many codes from your network. Try again in 2 minutes.");
  await button(page, "Use a recovery code").click();
  await button(page, "Use the authenticator app").click();
  await expect(alert(page)).toHaveCount(0);
  await button(page, "Cancel sign-in").click();
  await expect(heading(page, "Sign in")).toBeFocused();
});

test("an owner without two-step codes sets them up before anything else", async ({ page, context, isMobile }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const problems = watchForProblems(page);
  await signInAs(page, "missing");
  const sent = await answerApi(page, {
    [SETUP]: [200, APP],
    [CONFIRM]: [WRONG, [200, { recovery_codes: CODES }]],
  });
  await page.goto("/account/devices");
  await expect(page).toHaveURL(/\/protect-account$/);
  await expect(page.getByRole("img", { name: "QR code for your authenticator app" })).toBeVisible();
  await expect(page.getByText(APP.key)).toBeVisible();
  expect(sent).toHaveLength(1);
  await button(page, "Copy key").click();
  await expect(button(page, "Copied")).toBeVisible();
  if (!isMobile) expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(APP.key.replaceAll(" ", ""));
  await code(page).fill("000000");
  await button(page, "Turn on two-step codes").click();
  await expect(code(page)).toHaveAccessibleDescription(/This code is not right/);
  await code(page).fill("123456");
  await button(page, "Turn on two-step codes").click();
  await expect(heading(page, "Save your recovery codes")).toBeFocused();
  for (const text of CODES) await expect(page.getByText(text)).toBeVisible();
  await button(page, "Copy all").click();
  if (!isMobile) expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(CODES.join("\n"));
  expect(problems.filter((text) => !text.includes("422"))).toEqual([]);
  await signInAs(page, "owner");
  await button(page, "I saved them").click();
  await expect(page).toHaveURL(/\/projects$/);
  await page.goto("/protect-account");
  await expect(page).toHaveURL(/\/projects$/);
});

test("the setup starts again after too many tries, a pause or a failure", async ({ page }) => {
  await signInAs(page, "missing");
  const sent = await answerApi(page, {
    [SETUP]: [TOO_LATE, [500, { code: "internal" }], [200, APP]],
    [CONFIRM]: [OVER],
    "POST /auth/step-up": [[401, { code: "sign_in_failed" }], [204]],
  });
  await page.goto("/protect-account");
  await page.getByLabel("Password", { exact: true }).fill("velvet");
  await button(page, "Continue").click();
  await expect(alert(page)).toHaveText("This password is not right.");
  await button(page, "Continue").click();
  await expect(alert(page)).toContainText("Something went wrong on our side.");
  await button(page, "Try again").click();
  await code(page).fill("123456");
  await button(page, "Turn on two-step codes").click();
  await expect(alert(page)).toContainText("Start again with a new QR code");
  await button(page, "Get a new QR code").click();
  await expect(code(page)).toHaveValue("");
  expect(sent.filter(({ path }) => path.endsWith("setup"))).toHaveLength(4);
});

test("the setup page is only for people who need it", async ({ page }) => {
  await page.goto("/protect-account");
  await expect(page).toHaveURL(/\/sign-in$/);
});

test("a sensitive change asks for password and code when the last check is old", async ({ page }) => {
  await signInAs(page, "late");
  const sent = await answerApi(page, { "POST /auth/step-up": [[401, { code: "sign_in_failed" }], [204]] });
  await page.goto("/account/security");
  await button(page, "Change password").click();
  await expect(page).toHaveURL(/\/account\/security\/confirm\?for=password$/);
  const password = page.getByLabel("Password", { exact: true });
  await expect(password).toBeFocused();
  await password.fill("velvet");
  await code(page).fill("123456");
  await button(page, "Continue").click();
  await expect(alert(page)).toContainText("The password or the code is not right.");
  await signInAs(page, "owner");
  await button(page, "Continue").click();
  await expect(page).toHaveURL(/\/account\/security\?open=password$/);
  await expect(page.getByLabel("Current password", { exact: true })).toBeFocused();
  expect(sent[1].body).toEqual({ password: "velvet", code: "123456" });
});

test("every sensitive page leads to the check, and the check leads nowhere else", async ({ page }) => {
  await signInAs(page, "late");
  for (const [path, purpose] of [
    ["authenticator", "app"],
    ["recovery-codes", "codes"],
  ]) {
    await page.goto(`/account/security/${path}`);
    await expect(page).toHaveURL(new RegExp(`/confirm\\?for=${purpose}$`));
  }
  await page.goto("/account/security?open=password");
  await expect(button(page, "Change password")).toBeVisible();
  await page.goto("/account/profile?open=email");
  await button(page, "Change email").click();
  await expect(page).toHaveURL(/\/confirm\?for=email$/);
  for (const purpose of ["https://evil.example", "//evil.example", "constructor", "toString", ""]) {
    await page.goto(`/account/security/confirm?for=${encodeURIComponent(purpose)}`);
    await expect(page).toHaveURL("http://127.0.0.1:3100/account/security");
  }
  // Without two-step codes the form itself asks for the password, so there is nothing to confirm first.
  await signInAs(page, "plainlate");
  await page.goto("/account/security");
  await button(page, "Change password").click();
  await expect(page.getByLabel("Current password", { exact: true })).toBeFocused();
  await page.goto("/account/security/confirm?for=app");
  await expect(code(page)).toHaveCount(0);
});

test("the authenticator app is replaced in one page", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [SETUP]: [200, APP], [CONFIRM]: [200, { recovery_codes: CODES }] });
  await page.goto("/account/security");
  await page.getByRole("link", { name: "Replace the app" }).click();
  await expect(heading(page, "Replace your authenticator app")).toBeVisible();
  await expect(page.getByText(APP.key)).toBeVisible();
  await expect(page.getByRole("link", { name: "Keep the old app" })).toBeVisible();
  await code(page).fill("123456");
  await button(page, "Use this app").click();
  await expect(heading(page, "Save your recovery codes")).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: CODES[9] })).toBeVisible();
  await button(page, "I saved them").click();
  await expect(heading(page, "Security")).toBeVisible();
  expect(sent.map(({ path }) => path)).toEqual(["/auth/mfa/totp/setup", "/auth/mfa/totp/confirm"]);
});

test("a check that ran out on an open page asks again", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, {
    [SETUP]: TOO_LATE,
    "POST /auth/mfa/recovery-codes/regenerate": TOO_LATE,
    "POST /auth/password/change": TOO_LATE,
  });
  await page.goto("/account/security/recovery-codes");
  await expect(button(page, "Make 10 new codes")).toBeVisible();
  await signInAs(page, "late");
  await button(page, "Make 10 new codes").click();
  await expect(page).toHaveURL(/\/confirm\?for=codes$/);
});

test("new recovery codes are made only after a click", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /auth/mfa/recovery-codes/regenerate": [
      [429, { code: "too_many", retry_after_seconds: 7200 }],
      [200, { recovery_codes: CODES }],
    ],
  });
  await page.goto("/account/security");
  await page.getByRole("link", { name: "Make new codes" }).click();
  await expect(page.getByText("The 8 you have left stop working at once.")).toBeVisible();
  expect(sent).toHaveLength(0);
  await button(page, "Make 10 new codes").click();
  await expect(alert(page)).toHaveText("Too many new codes today. Try again in 2 hours.");
  await button(page, "Make 10 new codes").click();
  await expect(page.getByText(CODES[0])).toBeVisible();
});

test("two-step codes are turned off in place, except where they are needed", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /auth/mfa/disable": [[409, { code: "required_by_role" }], [204]],
  });
  await page.goto("/account/security");
  await expect(page.getByText("cannot be turned off")).toBeVisible();
  await expect(button(page, "Turn off")).toHaveCount(0);
  await signInAs(page, "member");
  await page.goto("/account/security");
  await button(page, "Turn off").click();
  const question = page.getByRole("group", { name: "Turn off two-step codes?" });
  await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(question).toHaveCount(0);
  await expect(button(page, "Turn off")).toBeFocused();
  expect(sent).toHaveLength(0);
  await button(page, "Turn off").click();
  await question.getByRole("button", { name: "Turn off" }).click();
  await expect(alert(page)).toHaveText("Your account needs two-step codes now, so they stay on.");
  await signInAs(page, "plain");
  await question.getByRole("button", { name: "Turn off" }).click();
  await expect(page.getByText("Two-step codes are off.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Turn on" })).toBeVisible();
});

test("a device is signed out in its row", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const phone = "0199f000-0000-7000-8000-000000000002";
  const sent = await answerApi(page, {
    [`DELETE /auth/sessions/${phone}`]: [[0], [204]],
    "POST /auth/sessions/revoke-all": [204],
  });
  await page.goto("/account/devices");
  await expect(page.getByRole("heading", { name: "3 devices, this one included" })).toBeVisible();
  const rows = page.getByRole("table", { name: "Signed-in devices" }).getByRole("row");
  await expect(rows).toHaveCount(4);
  await expect(rows.nth(1).getByRole("button")).toHaveCount(0);
  const opener = page.getByRole("button", { name: /^Sign out Safari on iPhone/ });
  await opener.click();
  const question = page.getByRole("group", { name: "Sign out Safari on iPhone?" });
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(opener).toBeFocused();
  await opener.click();
  await question.getByRole("button", { name: "Sign out device" }).click();
  await expect(alert(page)).toContainText("The server did not answer.");
  await question.getByRole("button", { name: "Sign out device" }).click();
  await expect(page.getByText("Safari on iPhone is signed out.")).toBeVisible();
  await expect(question).toHaveCount(0);
  await button(page, "Sign out everywhere else").click();
  const all = page.getByRole("group", { name: "Sign out 2 other devices?" });
  await signInAs(page, "plain");
  await all.getByRole("button", { name: "Sign out everywhere else" }).click();
  await expect(page.getByText("Every other device is signed out.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Only this device" })).toBeVisible();
  await expect(button(page, "Sign out everywhere else")).toHaveCount(0);
  expect(sent).toHaveLength(3);
  expect(problems.filter((text) => !text.includes("ERR_FAILED"))).toEqual([]);
});

test("the activity list uses plain words and the reader's own time", async ({ browser, isMobile }) => {
  const context = await browser.newContext({ baseURL: "http://127.0.0.1:3100", timezoneId: "Asia/Tokyo" });
  const page = await context.newPage();
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  await page.goto("/account/activity");
  const row = (text) => page.getByRole("row").filter({ hasText: text });
  await expect(row("Signed in with a two-step code")).toContainText(/6 October( \d{4})?, 07:40/);
  await expect(row("Two-step codes removed by someone who runs the server")).toBeVisible();
  // A newer server may know more words than this Studio.
  await expect(row("Account changed")).toBeVisible();
  if (!isMobile)
    await expect(page.getByRole("columnheader")).toHaveText(["What happened", "Device", "Address", "When"]);
  await page.getByRole("link", { name: "Older" }).click();
  await expect(page.getByText("There is nothing older than this.")).toBeVisible();
  await page.getByRole("link", { name: "Newest" }).click();
  await expect(row("Password changed")).toBeVisible();
  await page.goto("/account/activity?before=nonsense");
  await expect(row("Password changed")).toBeVisible();
  expect(problems).toEqual([]);
  await context.close();
});

for (const theme of ["dark", "light"]) {
  for (const place of ["", CENTERED]) {
    test(`signing in with a code is accessible and fits, ${place ? "centered" : "split"}, ${theme}`, async ({
      page,
    }) => {
      await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
      await answerApi(page, {
        "POST /auth/login": [200, { code_needed: true }],
        "POST /auth/mfa/totp/verify": [WRONG],
        "POST /auth/mfa/recovery-codes/verify": [OVER],
        [SETUP]: [200, APP],
        [CONFIRM]: [200, { recovery_codes: CODES }],
      });
      const look = async (where) => {
        await expectNoProblems(page, where);
        await expectNothingCutOff(page, where);
      };
      await passwordStep(page, `${place}/sign-in`);
      await code(page).fill("123456");
      await button(page, "Continue").click();
      await expect(code(page)).toHaveAccessibleDescription(/not right/);
      await look("a wrong code");
      await button(page, "Use a recovery code").click();
      await look("recovery code");
      await page.getByLabel("Recovery code", { exact: true }).fill(CODES[0]);
      await button(page, "Continue").click();
      await expect(heading(page, "Sign in again")).toBeVisible();
      await look("attempt over");
      await signInAs(page, "missing");
      await page.goto(`${place}/protect-account`);
      await expect(page.getByText(APP.key)).toBeVisible();
      await look("protect account");
      await code(page).fill("123456");
      await button(page, "Turn on two-step codes").click();
      await expect(heading(page, "Save your recovery codes")).toBeVisible();
      await look("recovery codes");
    });
  }

  test(`the pages for app and codes are accessible and fit, ${theme}`, async ({ page }) => {
    await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
    await signInAs(page, "owner");
    await answerApi(page, { [SETUP]: [200, APP], [CONFIRM]: [200, { recovery_codes: CODES }] });
    await page.goto("/account/security/authenticator");
    await expect(page.getByText(APP.key)).toBeVisible();
    await expectNoProblems(page, "authenticator");
    await expectNothingCutOff(page, "authenticator");
    await code(page).fill("123456");
    await button(page, "Use this app").click();
    await expect(page.getByText(CODES[0])).toBeVisible();
    await expectNoProblems(page, "codes");
    await expectNothingCutOff(page, "codes");
  });
}
