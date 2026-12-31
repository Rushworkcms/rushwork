import { expect } from "@playwright/test";

import { answerApi, expectNoProblems, expectNothingCutOff, signInAs, test, watchForProblems } from "./helpers";

const id = (number) => `0199f000-0000-7000-8000-${String(number).padStart(12, "0")}`;
const SITE = "/projects/example-site-7k2m";
const WIDTHS = [320, 390, 640, 768, 1024, 1280, 1399, 1400, 1536, 1728, 1920];
const LONG = "/projects/long-project-i9j0";

const PAGES = [
  "/projects",
  "/projects/new",
  LONG,
  `${SITE}/settings`,
  `${SITE}/settings/website`,
  `${SITE}/websites`,
  `${SITE}/websites/${id(44)}`,
  `${SITE}/environments`,
  `${SITE}/environments/${id(60)}`,
  `${SITE}/releases`,
  `${SITE}/releases/new`,
  `${SITE}/api`,
  `${SITE}/keys/${id(52)}`,
  `${SITE}/explorer`,
  `${SITE}/members/${id(32)}`,
  `${SITE}/content`,
  `${SITE}/media`,
  `${SITE}/media/${id(140)}`,
  `${SITE}/media/${id(140)}?tab=usage`,
  `${SITE}/media/folders/${id(161)}`,
  `${SITE}/media/trash`,
  `${SITE}/content/${id(120)}`,
  `${SITE}/types`,
  `${SITE}/types/article`,
  `${SITE}/types/article/versions`,
  `${SITE}/types/article/settings`,
];

for (const layout of ["wide", "centered"]) {
  for (const path of PAGES) {
    test(`${path} fits from 320 to 1920px, ${layout}`, async ({ page }) => {
      const problems = watchForProblems(page);
      await signInAs(page, "owner", layout);
      // The editor reads the titles of referenced entries and files from the browser.
      await page.route("**/api/v1/**/entries?**", (route) => route.fulfill({ json: { entries: [], more: false } }));
      await page.route("**/api/v1/**/media?**", (route) => route.fulfill({ json: { media: [], more: false } }));
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 }).first()).toBeVisible();
      await expectNothingCutOff(page, `${path} ${layout}`, WIDTHS);
      await page.setViewportSize({ width: 1728, height: 900 });
      for (const theme of ["dark", "light"]) {
        await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
        await expectNoProblems(page, `${path} ${layout} ${theme}`);
      }
      expect(problems).toEqual([]);
    });
  }
}

for (const [part, open, title, other] of [
  ["websites", id(40), "www.example.com", "xn--bcher-kva.example"],
  ["keys", id(50), "Website, server", "Website, browser"],
  ["members", id(31), "Content Editor", "Your Name"],
]) {
  test(`${part}: details open beside the list when there is room`, async ({ page }) => {
    await signInAs(page, "owner", "wide");
    await page.setViewportSize({ width: 1728, height: 900 });
    await page.goto(`${SITE}/${part}`);
    await page.getByRole("link", { name: `Open ${title}` }).click();
    await expect(page).toHaveURL(`${SITE}/${part}/${open}`);
    await expect(page.getByRole("heading", { level: 2, name: title })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    await expect(page.getByRole("table")).toBeVisible();
    await expect(page.getByRole("link", { name: `Open ${other}` })).toBeVisible();

    // The same address is a page of its own where there is no room.
    await page.setViewportSize({ width: 1399, height: 900 });
    await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
    await expect(page.getByRole("table")).toBeHidden();

    await page.setViewportSize({ width: 1728, height: 900 });
    await page.getByRole("link", { name: `Close ${title}` }).click();
    await expect(page).toHaveURL(`${SITE}/${part}`);
    await expect(page.getByRole("heading", { level: 2, name: title })).toHaveCount(0);
  });
}

test("centered keeps lists and details apart, and the content in the middle", async ({ page }) => {
  await signInAs(page, "owner", "centered");
  await page.setViewportSize({ width: 1920, height: 900 });
  await page.goto(`${SITE}/websites/${id(40)}`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("www.example.com");
  await expect(page.getByRole("table")).toHaveCount(0);
  await page.goto(`${SITE}/websites`);
  const main = await page.locator("#content").boundingBox();
  const title = await page.getByRole("heading", { level: 1 }).boundingBox();
  const last = await page.getByRole("link", { name: "Add website" }).boundingBox();
  const [left, right] = [title.x - main.x, main.x + main.width - last.x - last.width];
  expect(Math.abs(left - right)).toBeLessThan(2);
  expect(last.x + last.width - title.x).toBeCloseTo(1152, 0);
});

test("the layout is chosen in the account menu and remembered", async ({ page, isMobile }) => {
  test.skip(isMobile, "A phone has one layout.");
  await signInAs(page, "owner");
  await answerApi(page);
  await page.goto(SITE);
  await page.getByRole("button", { name: /^Account menu/ }).click();
  await expect(page.getByRole("menuitemradio", { name: "Wide layout" })).toBeChecked();
  await page.getByRole("menuitemradio", { name: "Centered layout" }).click();
  await expect(page.locator("[data-layout=centered]")).toHaveCount(1);
  // The menu stays open, so the effect can be seen.
  await expect(page.getByRole("menuitemradio", { name: "Centered layout" })).toBeChecked();
  const cookies = await page.context().cookies("http://127.0.0.1:3100");
  expect(cookies.find(({ name }) => name === "rushwork_layout")?.value).toBe("centered");
});
