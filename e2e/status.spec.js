import { expect } from "@playwright/test";

import { signInAs, test } from "./helpers.js";

// One stand-in server holds one state, so these run one after another in one browser.
test.describe.configure({ mode: "serial" });

const CASES = [
  ["ready", ["Running", "Running", "Running"]],
  ["redis-down", ["Running", "Running", "Not running"]],
  ["redis-off", ["Running", "Running", "Not used"]],
  ["database-down", ["Running", "Not running", "Not checked"]],
  ["broken", ["Not running", "Not checked", "Not checked"]],
];

test("the Status page tells the truth in every state, and Check again updates it", async ({
  page,
  request,
  isMobile,
}) => {
  test.skip(isMobile, "The state is shared, so one browser is enough");
  await signInAs(page, "owner");
  await page.goto("/status");
  for (const [state, words] of CASES) {
    await request.post(`http://127.0.0.1:8100/${state}`);
    await page.getByRole("button", { name: "Check again" }).click();
    const rows = page.getByRole("main").getByRole("listitem");
    for (const [index, word] of words.entries()) {
      await expect(rows.nth(index).getByText(word, { exact: true })).toBeVisible();
    }
  }
  await request.post("http://127.0.0.1:8100/ready");
});
