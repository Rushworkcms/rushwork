import { readdirSync } from "node:fs";
import { expect } from "@playwright/test";

import { expectNoProblems, expectNothingCutOff, test, watchForProblems } from "./helpers";

const PAGES = readdirSync("content/docs", { recursive: true })
  .filter((name) => name.endsWith(".mdx"))
  .map((name) => `/docs/${name.slice(0, -4)}`.replace(/\/index$/, ""));
// Every kind of content once: tables, code, steps, notes, the API and the permission list.
const KINDS = [
  "/docs",
  "/docs/start/server",
  "/docs/build/api-keys",
  "/docs/reference/endpoints/people",
  "/docs/reference/endpoints/entries",
  "/docs/reference/permissions",
];

for (const theme of ["dark", "light"]) {
  // One test for each page. All of them in one ran out of time on a busy computer.
  for (const path of KINDS) {
    test(`${path} is readable for everyone in the ${theme} theme`, async ({ page }) => {
      const problems = watchForProblems(page);
      await page.emulateMedia({ colorScheme: theme });
      await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await expectNoProblems(page, path);
      expect(problems).toEqual([]);
    });
  }
}

// In groups, so they can run at the same time.
for (let first = 0; first < PAGES.length; first += 8) {
  test(`pages ${first + 1} and on open without an account and fit every width`, async ({ page }) => {
    const problems = watchForProblems(page);
    for (const path of PAGES.slice(first, first + 8)) {
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 }), path).toBeVisible();
      await expectNothingCutOff(page, path);
    }
    expect(problems).toEqual([]);
  });
}

test("the search finds a page and an endpoint with the keyboard", async ({ page, isMobile }) => {
  await page.goto("/docs");
  const search = page.getByRole("combobox", { name: "Search the documentation" });
  // The key does nothing until the script of the page has loaded.
  await expect(async () => {
    if (isMobile) await search.focus();
    else await page.keyboard.press("/");
    await expect(search).toBeFocused({ timeout: 500 });
  }).toPass();

  await search.fill("recovery codes");
  // The first search after a start reads every page, which takes longer on a busy computer.
  await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true", { timeout: 20_000 });
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await expectNoProblems(page, "search results");

  await search.fill("zzzzqqqq");
  await expect(page.getByText('Nothing found for "zzzzqqqq". Try another word.')).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(search).toHaveValue("");

  await search.fill("Create a key");
  await expect(page.getByRole("option").first()).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/docs\/.+/);
});

test("a search that fails says so", async ({ page }) => {
  await page.route("**/docs/search?*", (route) => route.abort());
  await page.goto("/docs");
  await page.getByRole("combobox").fill("keys");
  await expect(page.getByText("The search did not answer. Try again.")).toBeVisible();
});

test("the menu, the parts of a page and the next page lead on", async ({ page, isMobile }) => {
  await page.goto("/docs/start/install");
  if (isMobile) {
    const menu = page.getByRole("button", { name: "Pages" });
    await menu.click();
    await expect(page.getByRole("navigation", { name: "Documentation" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveAttribute("aria-expanded", "false");
    await page.getByRole("button", { name: "On this page" }).click();
  } else {
    await expect(page.getByRole("link", { name: "Install on your computer" }).first()).toHaveAttribute(
      "aria-current",
      "page",
    );
  }
  const parts = page.getByRole("navigation", { name: "On this page" }).filter({ visible: true });
  await parts.getByRole("link", { name: "Create the first account" }).click();
  await expect(page).toHaveURL(/#create-the-first-account$/);
  await expect(page.getByRole("heading", { name: "Create the first account" })).toBeInViewport();

  await page.getByRole("navigation", { name: "Before and after" }).getByRole("link", { name: /^Next/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Create your first project" })).toBeVisible();
});

test("the menu holds every page, and the next links lead through all of them", async ({ page, isMobile }) => {
  test.skip(isMobile, "The same tree on every size.");
  await page.goto("/docs");
  // The menu of a phone is in the page too, and closed.
  const menu = page.getByRole("navigation", { name: "Documentation" }).locator("a");
  const listed = await menu.evaluateAll((links) => links.map((link) => link.getAttribute("href")));
  expect([...listed].sort()).toEqual([...PAGES].sort());

  const passed = [];
  for (let path = "/docs"; path;) {
    passed.push(path);
    const html = await (await page.request.get(path)).text();
    const links = html.slice(html.indexOf('aria-label="Before and after"')).split("</nav>")[0];
    path = passed.length <= PAGES.length && links.match(/href="([^"]+)"(?:(?!<\/a>).)*>Next</s)?.[1];
  }
  expect(passed).toEqual(listed);
});

test("branches open and close, and the open page is always in sight", async ({ page, isMobile }) => {
  const problems = watchForProblems(page);
  await page.goto("/docs/reference/endpoints/health");
  if (isMobile) await page.getByRole("button", { name: "Pages" }).click();
  const menu = page.getByRole("navigation", { name: "Documentation" }).filter({ visible: true });
  const here = menu.getByRole("link", { name: "Health" });
  await expect(here).toHaveAttribute("aria-current", "page");
  await expect(here).toBeInViewport();
  for (const name of ["Reference", "Programs", "Endpoints", "Server"])
    await expect(menu.getByRole("button", { name, exact: true })).toHaveAttribute("aria-expanded", "true");

  const run = menu.getByRole("button", { name: "Run", exact: true });
  await expect(run).toHaveAttribute("aria-expanded", "false");
  await run.focus();
  await page.keyboard.press("Enter");
  await expect(menu.getByRole("link", { name: "Watch the server" })).toBeVisible();
  await expectNoProblems(page, "open branches", isMobile ? "header" : undefined);
  await page.keyboard.press("Enter");
  await expect(menu.getByRole("link", { name: "Watch the server" })).toBeHidden();

  await run.click();
  await menu.getByRole("link", { name: "Watch the server" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Watch the server" })).toBeVisible();
  const way = page.getByRole("navigation", { name: "You are here" });
  await expect(way).toContainText("Look after it");
  await way.getByRole("link", { name: "Run" }).click();
  await expect(page).toHaveURL(/\/docs\/run$/);
  expect(problems).toEqual([]);
});

test("code is copied as it is written", async ({ page, context, isMobile }) => {
  test.skip(isMobile, "The same button on every size.");
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/docs/build/api-keys");
  await page.getByRole("button", { name: "Copy lib/rushwork.js" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Copied" })).toHaveCount(1);
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toContain("Authorization: `Bearer ${process.env.RUSHWORK_KEY}`");
  expect(copied.endsWith("});")).toBe(true);
});

test("an unknown page says so", async ({ page }) => {
  const answer = await page.goto("/docs/no-such-page");
  expect(answer.status()).toBe(404);
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
});

test("an unknown page keeps the menu and leads back", async ({ page }) => {
  expect((await page.goto("/docs/nowhere")).status()).toBe(404);
  await expect(page.getByRole("heading", { level: 1, name: "Page not found" })).toBeVisible();
  await expectNoProblems(page, "unknown page");
  await page.getByRole("link", { name: "Go to the documentation" }).click();
  await expect(page).toHaveURL(/\/docs$/);
});

test("the search shows a row of a table as words", async ({ page }) => {
  await page.goto("/docs");
  const answer = await page.request.get("/docs/search?query=not_signed_in");
  const words = (await answer.json()).map(({ content }) => content).join("\n");
  expect(words).toContain("There is no session, or it has ended");
  expect(words).not.toMatch(/[|`]|\*\*/);
});

test("a long name in a table never breaks inside of a word", async ({ page, isMobile }) => {
  await page.goto("/docs/run/configuration");
  // The parts of a name stand between places where a line may end.
  const broken = await page.locator("td code").evaluateAll((codes) =>
    codes.flatMap((code) =>
      [...code.childNodes]
        .filter((node) => node.nodeType === Node.TEXT_NODE)
        .filter((node) => {
          const range = document.createRange();
          range.selectNodeContents(node);
          return !/[\s-]/.test(node.data) && new Set([...range.getClientRects()].map(({ top }) => top)).size > 1;
        })
        .map((node) => node.data),
    ),
  );
  expect(broken, isMobile ? "phone" : "desktop").toEqual([]);
});
