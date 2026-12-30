import { expect } from "@playwright/test";

import { expectNoProblems, expectNothingCutOff, openMenuOnPhone, signInAs, test, watchForProblems } from "./helpers.js";

test.beforeEach(({ page }) => signInAs(page, "owner"));

test("the page policy is strict, changes every time and breaks nothing", async ({ page, request }) => {
  const problems = watchForProblems(page);
  await page.goto("/");
  await expect(page).toHaveURL(/\/projects$/);
  await expect(page.getByRole("heading", { level: 1, name: "Projects" })).toBeVisible();
  expect(problems).toEqual([]);

  const [first, second] = [await request.get("/sign-in"), await request.get("/sign-in")].map((answer) =>
    answer.headers(),
  );
  const policy = first["content-security-policy"];
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("frame-ancestors 'none'");
  expect(policy).not.toMatch(/unsafe-(inline|eval)/);
  expect(policy).not.toBe(second["content-security-policy"]);
  expect(first["x-content-type-options"]).toBe("nosniff");
  expect(first["referrer-policy"]).toBe("no-referrer");
  expect(first["cache-control"]).toContain("no-store");
  expect(first["x-powered-by"]).toBeUndefined();
});

test("the theme changes at once and is kept", async ({ page, isMobile }) => {
  const problems = watchForProblems(page);
  const light = page.getByRole(isMobile ? "radio" : "menuitemradio", { name: "Light theme" });
  const openThemes = async () => {
    await openMenuOnPhone(page);
    if (!isMobile) await page.getByRole("button", { name: "Account menu, Your Name you@example.com" }).click();
  };
  await page.goto("/status");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await openThemes();
  await light.click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await openThemes();
  await expect(light).toBeChecked();
  expect(problems).toEqual([]);
});

test("the sidebar folds, stays folded and keeps its names", async ({ page, isMobile }) => {
  test.skip(isMobile, "Phones have a menu instead");
  await page.goto("/status");
  const toggle = page.getByRole("button", { name: "Wide sidebar" });
  const sidebar = page.locator("aside");
  await expect(sidebar).toHaveCSS("width", "248px");
  await toggle.click();
  await expect(sidebar).toHaveCSS("width", "64px");
  await page.reload();
  await expect(sidebar).toHaveCSS("width", "64px");
  await expect(page.getByRole("link", { name: "Status" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("button", { name: "Account menu, Your Name you@example.com" })).toBeVisible();
});

test("the phone menu opens in the page and closes with Escape", async ({ page, isMobile }) => {
  test.skip(!isMobile, "Wide screens have the sidebar");
  await page.goto("/status");
  const button = page.getByRole("button", { name: "Menu", exact: true });
  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("link", { name: "Status" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  await page.getByRole("radio", { name: "Dark theme" }).focus();
  await page.keyboard.press("Escape");
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(button).toBeFocused();
});

test("the keyboard reaches everything, starting with the skip link", async ({ page, isMobile }) => {
  test.skip(isMobile, "Checked on wide screens");
  await page.goto("/status");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Skip to content" })).toBeFocused();
  await expect(page.getByRole("link", { name: "Skip to content" })).toBeInViewport();
  for (const name of [
    "Rushwork",
    "Projects",
    "Server projects",
    "Sign-in page",
    "Status",
    "Profile",
    "Security",
    "Devices",
    "Security activity",
  ]) {
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name, exact: true })).toBeFocused();
  }
  await page.keyboard.press("Tab");
  const account = page.getByRole("button", { name: "Account menu, Your Name you@example.com" });
  await expect(account).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Wide sidebar" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Check again" })).toBeFocused();

  await account.focus();
  await page.keyboard.press("Enter");
  for (const [role, name] of [
    ["menuitem", "Your account"],
    ["menuitem", "Documentation"],
    ["menuitemradio", "System theme"],
    ["menuitemradio", "Dark theme"],
    ["menuitemradio", "Light theme"],
    ["menuitemradio", "Centered layout"],
    ["menuitemradio", "Wide layout"],
    ["menuitem", "Sign out"],
  ]) {
    await expect(page.getByRole(role, { name })).toBeFocused();
    await page.keyboard.press("ArrowDown");
  }
  await page.keyboard.press("Escape");
  await expect(account).toBeFocused();
});

test("an unknown address says so and leads back", async ({ page }) => {
  const answer = await page.goto("/nowhere");
  expect(answer.status()).toBe(404);
  await page.getByRole("link", { name: "Go to the start page" }).click();
  await expect(page).toHaveURL(/\/projects$/);
});

for (const theme of ["dark", "light"]) {
  test(`no accessibility problems and nothing cut off, ${theme}`, async ({ page }) => {
    await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
    for (const path of ["/status", "/nowhere"]) {
      await page.goto(path);
      await openMenuOnPhone(page).catch(() => {});
      await expectNoProblems(page, path);
      await expectNothingCutOff(page, path);
    }
  });
}
