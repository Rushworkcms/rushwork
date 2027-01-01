import AxeBuilder from "@axe-core/playwright";
import { expect, test as base } from "@playwright/test";

export const CENTERED = "http://127.0.0.1:3101";
export const NEW = "http://127.0.0.1:3102";
export const DOWN = "http://127.0.0.1:3103";

/**
 * The streamed parts have taken their place, and the controls answer. Before that, a text can be there twice, and
 * React can put the old value back into a field.
 */
function isReady() {
  // A page that ends as "not found" leaves an empty one behind.
  const waiting = document.querySelectorAll('div[hidden][id^="S:"]');
  if ([...waiting].some((part) => part.textContent)) return false;
  // Editor.js makes controls of its own, which React never knows.
  const controls = document.querySelectorAll("#content :is(input, textarea, select, button):not(.codex-editor *)");
  return [...controls].every((node) => Object.keys(node).some((key) => key.startsWith("__react")));
}

/** `page.goto` waits until the page is ready, unless a test says itself how long to wait. */
export const test = base.extend({
  page: async ({ page }, run) => {
    const goto = page.goto.bind(page);
    page.goto = async (path, options) => {
      const answer = await goto(path, options);
      if (!options?.waitUntil) await page.waitForFunction(isReady);
      return answer;
    };
    await run(page);
  },
});

// Editor.js writes these five styles into its page. The policy refuses them, and globals.css has the same rules.
const REFUSED_STYLES = [
  "XJt+VG4GO/3UzuYzfgM8hXd1esyCUc8XFrjROetEixs=",
  "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=",
  "jWzOSiuXkc+25P/nXc5zB9eH/lP2wANF6pl026BYphc=",
  "3xk/4vimQaPGDuOrm0sl2iNXKnKRY3vf/hBJwXH/wjg=",
  "FhlryUmtfW8PYZ9r/LTpjPahwVmevaJdc0XSm73dJlI=",
];
const isRefusedStyle = (text) =>
  text.startsWith("Applying inline style violates") && REFUSED_STYLES.some((hash) => text.includes(`'sha256-${hash}'`));

export function watchForProblems(page) {
  const problems = [];
  page.on(
    "console",
    (message) => message.type() === "error" && !isRefusedStyle(message.text()) && problems.push(message.text()),
  );
  page.on("pageerror", (error) => problems.push(error.message));
  return problems;
}

/** `who` is a name from PEOPLE in fake-api.mjs, and `layout` is "wide" or "centered". */
export async function signInAs(page, who, layout) {
  await page
    .context()
    .addCookies([{ name: "__Host-cms_session", value: who, url: "https://127.0.0.1", secure: true, httpOnly: true }]);
  // A cookie of the browser takes the place of the header below, so the layout has to be one too.
  if (layout) {
    await page.context().addCookies([{ name: "rushwork_layout", value: layout, url: "http://127.0.0.1:3100" }]);
  }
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
  // After a change of the theme the colors fade over. Only the finished ones count. A turning sign never finishes.
  await page.evaluate(() =>
    Promise.allSettled(
      document
        .getAnimations()
        .filter((animation) => animation.effect.getComputedTiming().endTime !== Infinity)
        .map((animation) => animation.finished),
    ),
  );
  const light = (await page.locator("html").getAttribute("data-theme")) === "light";
  // While a page renews itself, its title can be missing for a moment. The last line waits for it instead.
  const axe = new AxeBuilder({ page }).disableRules("document-title");
  if (part) axe.include(part);
  if (light) axe.withRules(["color-contrast", "link-in-text-block"]);
  const { violations } = await axe.analyze();
  expect(
    violations.map(({ id, nodes }) => [id, nodes.map(({ html }) => html)]),
    where,
  ).toEqual([]);
  await expect(page).toHaveTitle(/\S/);
}

export async function expectNothingCutOff(page, where, widths = [320, 390, 640, 768, 1024, 1536]) {
  const size = page.viewportSize();
  for (const width of widths) {
    await page.setViewportSize({ width, height: 800 });
    // Not innerWidth: on phones it grows together with content that is too wide.
    const extra = async () => (await page.evaluate(() => document.documentElement.scrollWidth)) - width;
    // Some parts measure their room first, and change a moment after the window did.
    await expect.poll(extra, { message: `${where} at ${width}px` }).toBeLessThanOrEqual(0);
  }
  await page.setViewportSize(size);
}
