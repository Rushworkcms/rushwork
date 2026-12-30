import { expect } from "@playwright/test";

import {
  answerApi,
  expectNoProblems,
  expectNothingCutOff,
  openMenuOnPhone,
  signInAs,
  test,
  watchForProblems,
} from "./helpers.js";

const alert = (page) => page.getByRole("main").getByRole("alert");
const news = (page) => page.getByRole("main").getByRole("status").first();

test("a name is saved, and a problem stays at the field", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "PATCH /account/profile": [
      [200, {}],
      [422, { code: "invalid_fields", fields: { name: "required" } }],
    ],
  });
  await page.goto("/account/profile");
  const name = page.getByLabel("Name", { exact: true });
  await expect(name).toHaveValue("Your Name");
  await name.fill("New Name");
  await page.getByRole("button", { name: "Save name" }).click();
  await expect(news(page)).toHaveText("Your name is saved.");
  expect(sent[0].body).toEqual({ name: "New Name" });
  expect(problems).toEqual([]);
  await name.fill("");
  await page.getByRole("button", { name: "Save name" }).click();
  await expect(name).toBeFocused();
  await expect(name).toHaveAccessibleDescription("Type your name.");
});

test("the email changes in place and needs the password", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /auth/email/change": [
      [401, { code: "sign_in_failed" }],
      [202, {}],
    ],
  });
  await page.goto("/account/profile");
  await page.getByRole("button", { name: "Change email" }).click();
  await expect(page.getByLabel("New email", { exact: true })).toBeFocused();
  await page.getByLabel("New email", { exact: true }).fill("new@example.com");
  await page.getByLabel("Current password", { exact: true }).fill("wrong");
  await page.getByRole("button", { name: "Send confirmation" }).click();
  await expect(alert(page)).toHaveText("Your current password is not right.");
  await page.getByRole("button", { name: "Send confirmation" }).click();
  await expect(news(page)).toContainText("We sent a link to your new address.");
  expect(sent[1].body).toEqual({ new_email: "new@example.com", current_password: "wrong" });
});

test("a waiting change can be stopped, and an address can be confirmed later", async ({ page }) => {
  const sent = await answerApi(page, {
    "DELETE /auth/email/change": [204],
    "POST /auth/email/resend-verification": [202, { mail_is_slow: false }],
  });
  await signInAs(page, "changing");
  await page.goto("/account/profile");
  await expect(page.getByRole("heading", { name: "new@example.com" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Change email" })).toHaveCount(0);
  await page.getByRole("button", { name: "Stop this change" }).click();
  await expect(news(page)).toHaveText("The change is stopped. Your email stays as it is.");
  await signInAs(page, "unconfirmed");
  await page.goto("/account/profile");
  await page.getByRole("button", { name: "Send the link again" }).click();
  await expect(news(page)).toContainText("We sent a link to you@example.com.");
  expect(sent).toHaveLength(2);
});

test("the password changes in place and says what happened", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /auth/password/change": [[422, { code: "invalid_fields", fields: { new_password: "too_short" } }], [204]],
  });
  await page.goto("/account/security");
  await expect(page.getByText("Changed on 4 October 2026.")).toBeVisible();
  await page.getByRole("button", { name: "Change password" }).click();
  const fresh = page.getByLabel("New password", { exact: true });
  await page.getByLabel("Current password", { exact: true }).fill("old");
  await fresh.fill("new");
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(fresh).toBeFocused();
  await expect(fresh).toHaveAccessibleDescription(/Use at least 15 characters/);
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(news(page)).toContainText("Your password is changed.");
  expect(sent[1].body).toEqual({ current_password: "old", new_password: "new" });
  await expect(fresh).toHaveCount(0);
});

test("signing out says when it fails, then leaves", async ({ page, isMobile }) => {
  await signInAs(page, "owner");
  await answerApi(page, { "POST /auth/logout": [[0], [204]] });
  await page.goto("/account/profile");
  await openMenuOnPhone(page);
  if (!isMobile) await page.getByRole("button", { name: "Account menu, Your Name you@example.com" }).click();
  const button = page.getByRole(isMobile ? "button" : "menuitem", { name: "Sign out" });
  await button.click();
  await expect(button).toContainText("This did not work. Try again.");
  await signInAs(page, "ended");
  await button.click();
  await expect(page).toHaveURL(/\/sign-in$/);
});

test("a session that ends while a form is open leads to the sign-in", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { "PATCH /account/profile": [401, { code: "not_signed_in" }] });
  await page.goto("/account/profile");
  await signInAs(page, "ended");
  await page.getByRole("button", { name: "Save name" }).click();
  await expect(page.getByRole("heading", { name: "You were signed out" })).toBeVisible();
});

test("a page that cannot be read says so and offers another try", async ({ page }) => {
  await signInAs(page, "long");
  await page.goto("/account/profile");
  await expect(page.getByRole("heading", { name: "This page could not be shown" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
});

const LOOKS = [
  ["owner", "/account/profile", "Change email"],
  ["owner", "/account/security", "Change password"],
  ["owner", "/account/security?connected=google", "Add a passkey"],
  ["owner", "/account/security", "Remove My laptop"],
  ["owner", "/account/security?problem=taken&provider=github", "Connect GitHub"],
  ["owner", "/account/security", "Disconnect Google"],
  ["member", "/account/security", "Turn off"],
  ["plain", "/account/security"],
  ["late", "/account/security/confirm?for=codes", "Use a recovery code"],
  ["plainlate", "/account/security/confirm?for=app"],
  ["owner", "/account/security/recovery-codes"],
  ["owner", "/account/devices", "Sign out Safari on iPhone"],
  ["owner", "/account/devices", "Sign out everywhere else"],
  ["plain", "/account/devices"],
  ["owner", "/account/activity"],
  ["changing", "/account/profile"],
  ["unconfirmed", "/account/profile"],
  ["long", "/status"],
];

for (const theme of ["dark", "light"]) {
  for (const [who, path, open] of LOOKS) {
    test(`${path} for "${who}" ${open ? `with "${open}" ` : ""}is accessible and fits, ${theme}`, async ({
      page,
      isMobile,
    }) => {
      await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
      await signInAs(page, who);
      await page.goto(path);
      await expectNoProblems(page, path);
      await expectNothingCutOff(page, path);
      if (open) {
        await page.getByRole("button", { name: open }).click();
        await expectNoProblems(page, open);
        await expectNothingCutOff(page, open);
      }
      await openMenuOnPhone(page);
      if (!isMobile) await page.getByRole("button", { name: /^Account menu/ }).click();
      await expectNoProblems(page, "account menu");
    });
  }
}
