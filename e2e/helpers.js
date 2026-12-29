import AxeBuilder from "@axe-core/playwright";
import { expect } from "@playwright/test";

export const CENTERED = "http://127.0.0.1:3101";
export const NEW = "http://127.0.0.1:3102";
export const DOWN = "http://127.0.0.1:3103";

export function watchForProblems(page) {
  const problems = [];
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  page.on("pageerror", (error) => problems.push(error.message));
  return problems;
}

/** `who` is a name from PEOPLE in fake-api.mjs. */
export async function signInAs(page, who) {
  await page
    .context()
    .addCookies([{ name: "__Host-cms_session", value: who, url: "https://127.0.0.1", secure: true, httpOnly: true }]);
  await page.setExtraHTTPHeaders({ cookie: `__Host-cms_session=${who}` });
}

export async function openMenuOnPhone(page) {
  const button = page.getByRole("button", { name: "Menu", exact: true });
  if (await button.isVisible()) await button.click();
}

/**
 * Answers what the browser sends. `answers` maps "POST /auth/login" to `[status, body]`, or to a list of them, one per call.
 * Returns the bodies that were sent.
 */
export async function answerApi(page, answers = {}) {
  const sent = [];
  await page.route("**/api/v1/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/v1", "");
    if (path === "/auth/csrf") return route.fulfill({ json: { token: "test-token" } });
    const planned = answers[`${request.method()} ${path}`];
    if (!planned)
      return route.fulfill({ status: 500, json: { error: { code: "internal", request_id: "not-planned" } } });
    sent.push({ path, body: request.postDataJSON(), token: await request.headerValue("x-csrf-token") });
    const [status, body] = Array.isArray(planned[0]) ? (planned.length > 1 ? planned.shift() : planned[0]) : planned;
    if (status === 0) return route.abort();
    if (status === 204) return route.fulfill({ status });
    await route.fulfill({ status, json: status < 400 ? body : { error: { request_id: "test-request", ...body } } });
  });
  return sent;
}

/**
 * Every test runs in the dark theme too, so the light one is checked only for what a theme can change.
 * `part` is a selector, for when a menu has taken the place of the page.
 */
export async function expectNoProblems(page, where, part) {
  const light = (await page.locator("html").getAttribute("data-theme")) === "light";
  const axe = new AxeBuilder({ page });
  if (part) axe.include(part);
  if (light) axe.withRules(["color-contrast", "link-in-text-block"]);
  const { violations } = await axe.analyze();
  expect(
    violations.map(({ id, nodes }) => [id, nodes.map(({ html }) => html)]),
    where,
  ).toEqual([]);
}

export async function expectNothingCutOff(page, where) {
  const size = page.viewportSize();
  for (const width of [320, 390, 640, 768, 1024, 1536]) {
    await page.setViewportSize({ width, height: 800 });
    // Not innerWidth: on phones it grows together with content that is too wide.
    const extra = (await page.evaluate(() => document.documentElement.scrollWidth)) - width;
    expect(extra, `${where} at ${width}px`).toBeLessThanOrEqual(0);
  }
  await page.setViewportSize(size);
}
