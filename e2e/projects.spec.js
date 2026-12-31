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
const API = SITE;

const PAGES = {
  "/projects": "Projects",
  "/projects/new": "Create project",
  "/installation/projects": "Projects on this server",
  "/installation/sign-in-page": "Sign-in page",
  "/installation/projects/example-site-7k2m/limits": "Limits of Example site",
  "/installation/projects/long-project-i9j0/limits": /^Limits of /,
  "/installation/projects/no-such-project/limits": "Page not found",
  [`${SITE}/usage`]: "Usage",
  "/projects/new-project-g7h8/usage": "Usage",
  "/projects/second-project-a1b2/usage": "Usage",
  "/projects/third-project-c3d4/usage": "Usage",
  [SITE]: "Example site",
  "/projects/new-project-g7h8": "New project",
  "/projects/second-project-a1b2": "Second project",
  "/projects/third-project-c3d4": "Third project",
  "/projects/fourth-project-e5f6": "This project is suspended",
  "/projects/codes-project-k1l2": "Turn on two-step codes to open this project",
  "/projects/no-such-project": "There is nothing here",
  "/projects/second-project-a1b2/keys": "You cannot open API keys",
  "/projects?search=third&state=archived": "Projects",
  "/projects?search=nothing": "Projects",
  "/projects/unread-project-m3n4": "Unread project",
  "/projects/long-project-i9j0/settings": "Settings",
  "/projects/third-project-c3d4/settings": "Settings",
  [`${SITE}/settings?ask=delete`]: "Settings",
  [`${SITE}/settings/website`]: "Settings",
  "/projects/new-project-g7h8/settings/website": "Settings",
  "/projects/third-project-c3d4/settings/website": "Settings",
  [`${SITE}/settings/content`]: "Settings",
  "/projects/second-project-a1b2/settings/website": "You cannot open the settings",
  [`${SITE}/activity`]: "Activity",
  [`${SITE}/members`]: "Members",
  [`${SITE}/members/${id(31)}`]: "Content Editor",
  [`${SITE}/members/${id(1)}`]: "Your Name (you)",
  [`${SITE}/invitations`]: "Invitations",
  "/projects/new-project-g7h8/invitations": "Invitations",
  [`${SITE}/roles`]: "Roles",
  [`${SITE}/roles/${id(20)}`]: "Owner",
  [`${SITE}/roles/${id(23)}`]: "Guest",
  [`${SITE}/roles/new`]: "Create role",
  [`${SITE}/websites`]: "Websites",
  "/projects/new-project-g7h8/websites": "Websites",
  [`${SITE}/websites/new`]: "Add a website",
  [`${SITE}/websites/${id(40)}`]: "www.example.com",
  [`${SITE}/websites/${id(41)}`]: "preview.example.com",
  [`${SITE}/websites/${id(42)}`]: "xn--bcher-kva.example",
  [`${SITE}/websites/${id(43)}`]: "taken.example.com",
  [`${SITE}/websites/${id(44)}`]: /^long-name/,
  [`${SITE}/websites/${id(40)}?ask=move-development`]: "www.example.com",
  [`${SITE}/environments`]: "Environments",
  [`${SITE}/environments/${id(60)}`]: "Production",
  [`${SITE}/environments/${id(61)}`]: "Development",
  [`${SITE}/environments/${id(62)}`]: "Staging",
  [`/projects/unread-project-m3n4/environments/${id(62)}`]: "Staging, archived",
  [`/projects/new-project-g7h8/environments/${id(60)}`]: "Production",
  [`${SITE}/keys`]: "API",
  "/projects/new-project-g7h8/keys": "API",
  [`${SITE}/keys/new`]: "Create an API key",
  [`${SITE}/keys/${id(50)}`]: "Website, server",
};

for (const [path, title] of Object.entries(PAGES)) {
  test(`${path} is accessible, fits and has no errors`, async ({ page }) => {
    const problems = watchForProblems(page);
    await signInAs(page, "owner");
    const expected = await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    await expectNothingCutOff(page, path);
    for (const theme of ["dark", "light"]) {
      await page.evaluate((theme) => document.documentElement.setAttribute("data-theme", theme), theme);
      await expectNoProblems(page, `${path} ${theme}`);
    }
    // Chrome reports the status of a page that is not there as an error of its own.
    expect(problems.filter((text) => expected.status() !== 404 || !text.includes("404"))).toEqual([]);
  });
}

test("without a project the start page leads to the first one", async ({ page }) => {
  await signInAs(page, "plain");
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "No projects yet" })).toBeVisible();
  await page.getByRole("link", { name: "Create project" }).click();
  await expect(page).toHaveURL("/projects/new");
});

test("a project is created in three steps, and a problem opens its step", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /projects": [
      [422, { code: "invalid_fields", fields: { website: "full_address", preview_origin: "not_localhost" } }],
      [403, { code: "two_step_required" }],
      [201, { slug: "new-project-g7h8", name: "New project" }],
    ],
  });
  await page.goto("/projects/new");
  const next = page.getByRole("button", { name: "Continue" });
  const step = page.getByRole("list", { name: "Steps" }).locator("[aria-current=step]");
  await next.click();
  await expect(page.getByText("Type a name for the project.")).toBeVisible();
  await expect(step).toHaveText("Project");
  await page.getByLabel("Project name").fill("New project");
  await page.getByLabel("Description, optional").fill("What it is for.");
  await next.click();
  await expect(step).toHaveText("Website");
  await expect(page.getByLabel("Hostname, optional")).toBeFocused();
  await expectNoProblems(page, "second step");
  await page.getByLabel("Hostname, optional").fill("https://www.example.com/blog");
  // Enter moves on too, and sends nothing before the last step.
  await page.keyboard.press("Enter");
  await expect(step).toHaveText("Environments");
  await expect(page.getByRole("checkbox", { name: "Production" })).toBeDisabled();
  await page.getByRole("checkbox", { name: "Staging" }).check();
  await page.getByLabel("Address for previews, optional").fill("www.example.com");
  await expectNoProblems(page, "third step");
  await expectNothingCutOff(page, "third step");
  expect(sent).toEqual([]);

  const create = page.getByRole("button", { name: "Create project" });
  await create.click();
  await expect(step).toHaveText("Website");
  await expect(page.getByText(/This is a full address/)).toBeVisible();
  await page.getByLabel("Hostname, optional").fill("");
  await next.click();
  await expect(page.getByLabel("Address for previews, optional")).toHaveValue("www.example.com");
  await page.getByLabel("Address for previews, optional").fill("http://localhost:4000");
  await create.click();
  await expect(page.getByRole("link", { name: "Set them up" })).toBeVisible();

  await page.getByRole("button", { name: "Change name and description" }).click();
  await expect(page.getByLabel("Project name")).toHaveValue("New project");
  await next.click();
  await next.click();
  await create.click();
  await expect(page).toHaveURL("/projects/new-project-g7h8");
  await expect(page.getByText("New project is ready, and you are its owner.")).toBeVisible();
  const last = { name: "New project", description: "What it is for.", website: null, staging: true };
  expect(sent.at(-1).body).toEqual({ ...last, preview_origin: "http://localhost:4000" });
});

test("the list is searched, filtered and sorted by its address", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto("/projects");
  const rows = page.getByRole("table", { name: "Projects", exact: true }).getByRole("row");
  await expect(rows).toHaveCount(9);
  await page.getByRole("link", { name: "Next page" }).click();
  await expect(page.getByText("There are no more projects.")).toBeVisible();
  await page.getByRole("link", { name: "First page" }).click();
  await page.getByLabel("State").selectOption("archived");
  await expect(page).toHaveURL("/projects?state=archived");
  await expect(rows).toHaveCount(2);
  await page.getByLabel("Search projects").fill("second");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/search=second/);
  await expect(page.getByText('No project has "second" in its name.')).toBeVisible();
  await page.getByRole("link", { name: "Show every project" }).click();
  await expect(rows).toHaveCount(9);
});

test("the menu of a row offers only what the role allows", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${API}/archive`]: [204] });
  await page.goto("/projects");
  const items = page.getByRole("menuitem");
  await page.getByRole("button", { name: "More for Second project" }).click();
  await expect(items).toHaveText(["Leave project"]);
  await page.keyboard.press("Escape");
  const more = page.getByRole("button", { name: "More for Example site" });
  await expect(page.getByRole("button", { name: "More for Second project" })).toBeFocused();
  await more.click();
  await expect(items).toHaveText([
    "Settings",
    "Websites",
    "Environments",
    "Members",
    "Archive project",
    "Leave project",
  ]);
  await expectNoProblems(page, "open menu of a row", "[role=menu]");
  await items.filter({ hasText: "Archive project" }).click();
  await expect(page.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(more).toBeFocused();
  await more.click();
  await items.filter({ hasText: "Archive project" }).click();
  await page.getByRole("button", { name: "Archive project" }).click();
  await expect(page.getByText("Example site is archived.")).toBeVisible();
  expect(sent).toHaveLength(1);
});

test("the overview warns when keys exist and none reads production", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto("/projects/unread-project-m3n4");
  await expect(page.getByText("No website can read production yet")).toBeVisible();
  await expect(page.getByRole("link", { name: "Create production key" })).toBeVisible();
  for (const path of [SITE, "/projects/new-project-g7h8", "/projects/second-project-a1b2"]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { name: "Set up" })).toBeVisible();
    await expect(page.getByText("No website can read production yet")).toHaveCount(0);
  }
  // A viewer may not open the activity, so the overview does not show it either.
  await expect(page.getByRole("heading", { name: "Recent activity" })).toHaveCount(0);
});

test("website defaults are saved as a whole, and never over somebody else's change", async ({ page }) => {
  await signInAs(page, "owner");
  const saved = (changed_at) => ({ website: { changed_at, value: {} }, content: { changed_at: null, value: {} } });
  const sent = await answerApi(page, {
    [`PATCH ${API}/settings`]: [
      [422, { code: "invalid_fields", fields: { title_pattern: "title_missing" } }],
      [409, { code: "changed_meanwhile" }],
      [200, saved("2026-10-06T10:00:00Z")],
      [200, saved("2026-10-06T10:01:00Z")],
    ],
  });
  await page.goto(`${SITE}/settings/website`);
  const save = page.getByRole("button", { name: "Save website defaults" });
  await page.getByLabel("German").fill("a".repeat(161));
  await save.click();
  await expect(page.getByText("Use at most 160 characters.")).toBeVisible();
  expect(sent).toEqual([]);
  await page.getByLabel("German").fill("Neues aus dem Laden.");
  await page.getByLabel("Title of a page").fill("Example site");
  await save.click();
  await expect(page.getByText(/Every page would get the same title/)).toBeVisible();
  await page.getByLabel("Title of a page").fill("{title} at Example site");
  await save.click();
  await expect(page.getByText(/^Someone else saved this/)).toBeVisible();
  await expect(page.getByLabel("German")).toHaveValue("Neues aus dem Laden.");
  await save.click();
  await expect(page.getByText("Saved. Your websites get the new texts with their next request.")).toBeVisible();
  await save.click();
  await expect.poll(() => sent.length).toBe(4);
  expect(sent[0].body.website.value).toMatchObject({
    descriptions: { de: "Neues aus dem Laden." },
    share_picture: null,
  });
  expect(sent.map(({ body }) => body.website.changed_at)).toEqual([
    "2026-10-05T09:30:00Z",
    "2026-10-05T09:30:00Z",
    "2026-10-05T09:30:00Z",
    "2026-10-06T10:00:00Z",
  ]);
});

test("content defaults and the description are saved", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`PATCH ${API}/settings`]: [200, { content: { changed_at: "2026-10-06T10:00:00Z", value: {} } }],
    [`PATCH ${API}`]: [200, {}],
  });
  await page.goto(`${SITE}/settings/content`);
  await page.getByRole("checkbox").uncheck();
  await page.getByRole("button", { name: "Save content defaults" }).click();
  await expect(page.getByText(/^Saved. It counts for every content type/)).toBeVisible();
  await page.goto(`${SITE}/settings`);
  await page.getByLabel("Description").fill("Something else.");
  await page.getByRole("button", { name: "Save description" }).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent.map(({ body }) => body)).toEqual([
    { content: { changed_at: null, value: { needs_review: false } } },
    { description: "Something else." },
  ]);
});

test("an archived project shows its settings and saves nothing", async ({ page }) => {
  await signInAs(page, "owner");
  for (const part of ["website", "content"]) {
    await page.goto(`/projects/third-project-c3d4/settings/${part}`);
    await expect(page.getByRole("checkbox")).toBeDisabled();
    await expect(page.getByRole("button", { name: /^Save/ })).toHaveCount(0);
  }
});

test("a list keeps its shape while it loads", async ({ page }) => {
  await signInAs(page, "slow");
  for (const [path, words, after] of [
    ["/projects", "Loading your projects", "Every project you belong to."],
    [`${SITE}/websites`, "Loading the websites", "www.example.com"],
    [`${SITE}/environments`, "Loading the environments", "What your live website reads."],
    [`${SITE}/releases`, "Loading the releases", "5 content types and 40 entries"],
    [`${SITE}/keys`, "Loading the keys", "Website, server"],
    [`${SITE}/webhooks`, "Loading the webhooks", "Build the website again"],
    [SITE, "Loading the page", "Recent activity"],
  ]) {
    await page.goto(path, { waitUntil: "commit" });
    await expect(page.getByText(words)).toBeVisible();
    const names = () => page.locator("table").first().locator("thead th").allTextContents();
    const columns = await names();
    await expect(page.getByText(after, { exact: true })).toBeVisible();
    await expect(page.getByText(words)).toHaveCount(0);
    if (path === SITE) continue; // Not a list.
    // Only the column with the buttons may be new.
    const all = await names();
    expect(all.slice(0, columns.length)).toEqual(columns);
    expect(all.length - columns.length).toBeLessThan(2);
  }
});

test("a project one is not in answers 404", async ({ page }) => {
  await signInAs(page, "owner");
  for (const path of ["/projects/no-such-project", "/projects/no-such-project/websites"]) {
    const answer = await page.goto(path);
    expect(answer.status()).toBe(404);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("There is nothing here");
  }
});

test("the navigation lists only what the role allows", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto("/projects/second-project-a1b2");
  await openMenuOnPhone(page);
  const names = page.getByRole("navigation", { name: "Main" }).filter({ visible: true }).getByRole("link");
  await expect(names).toHaveText(["Overview", "Content", "Planned", "Media", "Releases", "API", "Usage"]);
  await page.goto(SITE);
  await openMenuOnPhone(page);
  await expect(names).toHaveText([
    "Overview",
    "Content",
    "Planned",
    "Media",
    "Content types",
    "Languages",
    "Websites",
    "Environments",
    "Releases",
    "API",
    "Webhooks",
    "Apps",
    "Members",
    "Invitations",
    "Roles",
    "Settings",
    "Usage",
    "Activity",
  ]);
  await expect(names.filter({ hasText: "Overview" })).toHaveAttribute("aria-current", "page");
});

test("someone who does not run the server sees none of its pages", async ({ page }) => {
  await signInAs(page, "member");
  for (const path of [
    "/installation/projects",
    "/installation/projects/example-site-7k2m/limits",
    "/installation/sign-in-page",
  ]) {
    const answer = await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Page not found");
    expect([200, 404]).toContain(answer.status());
  }
  await page.goto("/projects");
  await openMenuOnPhone(page);
  await expect(page.getByRole("link", { name: "Server projects" })).toHaveCount(0);
});

test("the picker finds a project and leads to it", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/members`);
  const picker = page.getByRole("button", { name: /Project:/ });
  await picker.click();
  const field = page.getByLabel("Search your projects");
  await expect(field).toBeFocused();
  await expectNoProblems(page, "open picker");
  await field.fill("zebra");
  await expect(page.getByText('No project has "zebra" in its name.')).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(picker).toBeFocused();
  await page.keyboard.press("Enter");
  await field.fill("SECOND");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("link", { name: "Second project" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL("/projects/second-project-a1b2");
  await expect(field).toHaveCount(0);
});

test("deleting asks for the name, and for the password when the last check is old", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`DELETE ${API}`]: [
      [422, { code: "invalid_fields", fields: { name: "other_name" } }],
      [200, { erase_at: "2027-01-28T09:30:00Z" }],
    ],
  });
  await page.goto(`${SITE}/settings`);
  await page.getByRole("button", { name: "Delete project" }).click();
  await expect(page.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Delete project" })).toBeFocused();
  await page.keyboard.press("Enter");
  await page.getByLabel("Type Example site to confirm").fill("example");
  await page.getByRole("button", { name: "Delete project" }).click();
  await expect(page.getByText(/This is not the name of the project/)).toBeVisible();
  await page.getByLabel("Type Example site to confirm").fill("Example site");
  await page.getByRole("button", { name: "Delete project" }).click();
  await expect(page).toHaveURL("/projects");
  await expect(page.getByText("Example site is deleted. You can restore it for 30 days.")).toBeVisible();
  expect(sent.map(({ body }) => body)).toEqual([{ name: "example" }, { name: "Example site" }]);
});

test("an old check leads to the password page and back to the question", async ({ page }) => {
  await signInAs(page, "late");
  await answerApi(page, {
    [`POST ${API}/archive`]: [403, { code: "step_up_required" }],
    "POST /auth/step-up": [204],
  });
  await page.goto(`${SITE}/settings`);
  await page.getByRole("button", { name: "Archive project" }).click();
  await page.getByRole("button", { name: "Archive project" }).click();
  await expect(page).toHaveURL(/confirm\?at=/);
  // A full load, and the form works only after it.
  await page.waitForLoadState();
  await page.getByLabel("Password", { exact: true }).fill("four quiet painted lanterns");
  await page.getByLabel("6-digit code").fill("123456");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page).toHaveURL(`${SITE}/settings?ask=archive`);
  await expect(page.getByRole("group", { name: "Archive Example site?" })).toBeVisible();
  // Only pages of a project or the server can be reached this way.
  for (const at of ["https://evil.example", "//evil.example", "/account/devices", "/projects/a\\b"]) {
    await page.goto(`/account/security/confirm?at=${encodeURIComponent(at)}`);
    await expect(page).toHaveURL("/account/security");
  }
});

test("the only owner cannot leave", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [`DELETE ${API}/members/${id(1)}`]: [409, { code: "last_owner" }] });
  await page.goto("/projects");
  await page.getByRole("button", { name: "More for Example site" }).click();
  await page.getByRole("menuitem", { name: "Leave project" }).click();
  await page.getByRole("button", { name: "Leave project" }).click();
  await expect(page.getByText(/You are the only owner/)).toBeVisible();
});

test("a role is changed only after a question", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`PATCH ${API}/members/${id(31)}`]: [200, {}] });
  await page.goto(`${SITE}/members/${id(31)}`);
  await page.getByLabel("Role in Example site").selectOption("Admin");
  await page.getByRole("button", { name: "Save role" }).click();
  await expect(page.getByText(/They must turn on two-step codes/)).toBeVisible();
  await page.getByRole("button", { name: "Change role" }).click();
  await expect(page.getByText("Content Editor now has the role Admin.")).toBeVisible();
  expect(sent[0].body).toEqual({ role_id: id(21) });
});

test("an invitation goes out, and an owner cannot be invited", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`POST ${API}/invitations`]: [
      [409, { code: "already_member" }],
      [201, {}],
    ],
  });
  await page.goto(`${SITE}/invitations`);
  await expect(page.getByLabel("Role").locator("option")).toHaveText(["Admin", "Editor", "Guest"]);
  await page.getByLabel("Email").fill("editor@example.com");
  await page.getByRole("button", { name: "Send invitation" }).click();
  await expect(page.getByText("This person is already in the project.")).toBeVisible();
  await page.getByLabel("Email").fill("invited@example.com");
  await page.getByRole("button", { name: "Send invitation" }).click();
  await expect(page.getByText(/We are sending an invitation to invited@example.com/)).toBeVisible();
  await expect(page.getByLabel("Email")).toHaveValue("");
  expect(sent[1].body).toEqual({ email: "invited@example.com", role_id: id(22) });
});

test("an old check leads to the password page before an invitation", async ({ page }) => {
  await signInAs(page, "late");
  await answerApi(page, { [`POST ${API}/invitations`]: [403, { code: "step_up_required" }] });
  await page.goto(`${SITE}/invitations`);
  await page.getByLabel("Email").fill("invited@example.com");
  await page.getByRole("button", { name: "Send invitation" }).click();
  await expect(page).toHaveURL(`/account/security/confirm?at=${encodeURIComponent(`${SITE}/invitations`)}`);
  await expect(page.getByLabel("Password", { exact: true })).toBeVisible();
});

test("a role holds the chosen permissions", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { [`POST ${API}/roles`]: [201, {}] });
  await page.goto(`${SITE}/roles/new`);
  await page.getByLabel("Role name").fill("Translator");
  await page.getByLabel("Change content", { exact: false }).last().check();
  await page.getByRole("button", { name: "Create role" }).click();
  await expect(page).toHaveURL(`${SITE}/roles`);
  await expect(page.getByText("Translator is ready.")).toBeVisible();
  expect(sent[0].body.permissions).toContain("project.read");
  await page.goto(`${SITE}/roles/${id(20)}`);
  await expect(page.getByRole("checkbox").first()).toBeDisabled();
  await expect(page.getByRole("button", { name: "Save role" })).toHaveCount(0);
});

test("a website shows its record and asks again", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [`POST ${API}/websites/${id(40)}/check`]: [202, { checked_at: "2026-10-05T09:30:00Z" }] });
  await page.goto(`${SITE}/websites/${id(40)}`);
  await expect(page.getByText("_rushwork-challenge.www", { exact: true })).toBeVisible();
  await expect(page.getByText("_rushwork-challenge.www.example.com", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Check again" }).first().click();
  await expect(page.getByRole("button", { name: "Checking..." })).toBeVisible();
  await page.goto(`${SITE}/websites/${id(44)}`);
  await expect(page.getByRole("button", { name: "Get a new record" })).toBeVisible();
  await expect(page.getByText("DNS record", { exact: true })).toHaveCount(0);
});

test("the chosen environment filters the lists and is remembered for one project", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/websites`);
  const picker = page.getByRole("button", { name: /^Environment:/ });
  await expect(picker).toHaveText("Environment:Production");
  await expect(page.getByRole("link", { name: "www.example.com", exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "preview.example.com", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "1 more website reads development." }).click();
  await expect(picker).toHaveText("Environment:Development");
  await expect(page.getByRole("link", { name: "preview.example.com", exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "www.example.com", exact: true })).toHaveCount(0);
  await expect(page.getByText("A page on http://localhost needs no entry here.")).toBeVisible();

  // The other lists follow, and a new thing starts there.
  await page.goto(`${SITE}/keys`);
  await expect(page.getByText("Development only.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Website, server", exact: true })).toHaveCount(0);
  for (const path of ["keys/new", "websites/new", "webhooks/new"]) {
    await page.goto(`${SITE}/${path}`);
    await expect(page.getByRole("radio", { name: "Development" })).toBeChecked();
  }

  // With the keyboard alone, and back to the button.
  await page.goto(`${SITE}/webhooks`);
  await picker.press("Enter");
  await expect(page.getByRole("menuitemradio", { name: "Development" })).toBeChecked();
  await expectNoProblems(page, "open environment menu", "[role=menu]");
  await expectNothingCutOff(page, "open environment menu");
  await page.keyboard.press("End");
  await expect(page.getByRole("menuitem", { name: "All environments" })).toBeFocused();
  // Production, staging, development, and the link.
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("menuitemradio", { name: "Development" })).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("menuitemradio", { name: "Staging" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(picker).toHaveText("Environment:Staging");
  await expect(picker).toBeFocused();

  await page.goto(`${SITE}/environments`);
  await expect(picker).toHaveCount(0);
  await expect(page.getByText("Your lists show this one")).toHaveCount(1);
  // Another project has its own choice, and one without staging never shows it.
  for (const path of ["/projects/unread-project-m3n4/keys", "/projects/new-project-g7h8/keys"]) {
    await page.goto(path);
    await expect(picker).toHaveText("Environment:Production");
  }
  const cookies = await page.context().cookies(`http://127.0.0.1:3100${SITE}/keys`);
  expect(cookies.find(({ name }) => name === "rushwork_environment")).toMatchObject({ value: "staging", path: SITE });
});

test("a website moves, gets a name and becomes the main one", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${API}/websites/${id(40)}`;
  const sent = await answerApi(page, {
    [`PATCH ${path}`]: [
      [200, { name: "Store" }],
      [200, {}],
      [403, { code: "permission_denied" }],
      [200, {}],
    ],
  });
  await page.goto(`${SITE}/websites/${id(40)}`);
  await page.getByLabel("Name, optional").fill("Store");
  await page.getByRole("button", { name: "Save name" }).click();
  await expect(page.getByText("www.example.com is called Store now.")).toBeVisible();
  await page.getByRole("button", { name: "Remove as main website" }).click();
  await expect(page.getByText("www.example.com is not the main website any more.")).toBeVisible();

  const move = page.getByRole("button", { name: "Move to another environment" });
  await move.click();
  await expect(page.getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(move).toBeFocused();
  await move.click();
  await page.getByRole("radio", { name: "Staging" }).check();
  await expect(
    page.getByText(/what is published in staging\. The keys of production stop working on it/),
  ).toBeVisible();
  await expectNoProblems(page, "question to move");
  await page.getByRole("button", { name: "Move to staging" }).click();
  await expect(page.getByText(/Your role in this project does not allow this/)).toBeVisible();
  await page.getByRole("button", { name: "Move to staging" }).click();
  await expect(page.getByText("www.example.com reads staging now. Its proof is unchanged.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Environment:/ })).toHaveText("Environment:Staging");
  const moved = { environment: "staging" };
  expect(sent.map(({ body }) => body)).toEqual([{ name: "Store" }, { main: false }, moved, moved]);
});

test("an old check leads to the password page before a move, and back to the question", async ({ page }) => {
  await signInAs(page, "late");
  await answerApi(page, { [`PATCH ${API}/websites/${id(40)}`]: [403, { code: "step_up_required" }] });
  const path = `${SITE}/websites/${id(40)}?ask=move-staging`;
  await page.goto(path);
  await page.getByRole("button", { name: "Move to staging" }).click();
  await expect(page).toHaveURL(`/account/security/confirm?at=${encodeURIComponent(path)}`);
});

test("one environment shows who reads it, and leads to the filtered lists", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/environments`);
  await page.getByRole("link", { name: "Open development" }).click();
  await expect(page).toHaveURL(`${SITE}/environments/${id(61)}`);
  await expect(page.getByText("preview.example.com lost its DNS record.")).toBeVisible();
  await expect(page.getByText("1 secret. Never used.")).toBeVisible();
  await expect(page.getByText("Publish to development")).toBeVisible();
  await page.getByRole("link", { name: "Open keys" }).click();
  await expect(page).toHaveURL(`${SITE}/keys`);
  await expect(page.getByText("Development only.")).toBeVisible();
  await page.goto(`${SITE}/environments/${id(60)}`);
  await expect(page.getByText("128 published entries")).toBeVisible();
  await expect(page.getByText("Owner and Admin.")).toHaveCount(2);
  await expect(page.getByRole("button", { name: /Archive/ })).toHaveCount(0);
});

test("staging is archived and opened again", async ({ page }) => {
  await signInAs(page, "owner");
  const path = `${API}/environments/${id(62)}`;
  const sent = await answerApi(page, {
    [`POST ${path}/archive`]: [200, {}],
    "POST /projects/unread-project-m3n4/environments/0199f000-0000-7000-8000-000000000062/reopen": [200, {}],
  });
  await page.goto(`${SITE}/environments/${id(62)}`);
  await page.getByRole("button", { name: "Archive staging" }).click();
  await expectNoProblems(page, "question to archive");
  await page.getByRole("button", { name: "Archive staging" }).click();
  await expect(page.getByText("Staging is archived. Production and development are unchanged.")).toBeVisible();
  await page.goto("/projects/unread-project-m3n4/environments");
  await page.getByRole("button", { name: "Reopen staging" }).click();
  await expect(page.getByText("Staging is open again, with its websites and keys.")).toBeVisible();
  expect(sent).toHaveLength(2);
});

test("a right for production goes together with the one it belongs to", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/roles/new`);
  const box = (key) => page.locator(`input[value="${key}"]`);
  await box("content.publish_production").check();
  await expect(box("content.publish")).toBeChecked();
  await expect(box("keys.manage")).not.toBeChecked();
  await box("content.publish").uncheck();
  await expect(box("content.publish_production")).not.toBeChecked();
});

test("a key is shown once", async ({ page }) => {
  await signInAs(page, "owner");
  const KEY = "rw_pub_EXAMPLEKEY0000000000000000000000000000";
  const created = { name: "Website", kind: "public", environment: "production", ends_at: null, key: KEY };
  const sent = await answerApi(page, { [`POST ${API}/keys`]: [201, created] });
  await page.goto(`${SITE}/keys/new`);
  await page.getByLabel("Key name").fill("Website");
  await page.getByRole("checkbox", { name: /Read drafts too/ }).check();
  await page.getByRole("radio", { name: "Public" }).check();
  await expect(page.getByRole("checkbox", { name: /Read drafts too/ })).toHaveCount(0);
  await page.getByRole("radio", { name: "No end" }).check();
  await page.getByRole("button", { name: "Create key" }).click();
  await expect(page.getByRole("heading", { name: "Copy your key now" })).toBeVisible();
  await expect(page.getByText(KEY, { exact: true })).toBeVisible();
  await expectNoProblems(page, "shown key");
  await expectNothingCutOff(page, "shown key");
  await page.getByRole("button", { name: "I saved the key" }).click();
  await expect(page).toHaveURL(`${SITE}/keys`);
  await page.goBack();
  await expect(page.getByText(KEY)).toHaveCount(0);
  expect(sent[0].body).toEqual({
    name: "Website",
    kind: "public",
    environment: "production",
    lifetime: "no_end",
    drafts: false,
    per_minute: 600,
    networks: [],
  });
});

test("a revoked key says so in the list", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, { [`POST ${API}/keys/${id(50)}/revoke`]: [204] });
  await page.goto(`${SITE}/keys/${id(50)}`);
  await page.getByRole("button", { name: "Revoke key" }).click();
  await page.getByRole("button", { name: "Revoke key" }).click();
  await expect(page).toHaveURL(`${SITE}/keys`);
  await expect(page.getByText("Website, server is revoked. It no longer works anywhere.")).toBeVisible();
});

const INVITATION = {
  project: "Example site",
  role: "Editor",
  invited_by: "Site Admin",
  address: "in***@example.com",
  needs_two_step: true,
};
const invited = (visitor) => ({ "POST /invitations/inspect": [200, { ...INVITATION, visitor }] });

test("an invitation leads each visitor to the right step", async ({ page }) => {
  const problems = watchForProblems(page);
  await answerApi(page, invited("sign_in"));
  await page.goto("/invitation#TOKEN");
  await expect(page.getByRole("heading", { name: "Join Example site" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Sign in to join" })).toHaveAttribute(
    "href",
    "/sign-in?next=/invitation#TOKEN",
  );
  for (const visitor of ["new_account", "other_address", "ready"]) {
    await page.unrouteAll();
    await answerApi(page, invited(visitor));
    await page.reload();
    await expect(page.getByText(/in\*\*\*@example\.com/)).toBeVisible();
    await expectNoProblems(page, visitor);
    await expectNothingCutOff(page, visitor);
  }
  expect(problems).toEqual([]);
});

test("a new person joins with a name and a password", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    ...invited("new_account"),
    "POST /invitations/accept": [
      [422, { code: "invalid_fields", fields: { password: "too_short" } }],
      [200, { project: "example-site-7k2m" }],
    ],
  });
  await page.goto("/invitation#TOKEN");
  await page.getByLabel("Name").fill("New Editor");
  await page.getByLabel("Password", { exact: true }).fill("short");
  await page.getByRole("button", { name: "Create account and join" }).click();
  await expect(page.getByText("Use at least 15 characters.")).toBeVisible();
  await page.getByLabel("Password", { exact: true }).fill("four quiet painted lanterns");
  await page.getByRole("button", { name: "Create account and join" }).click();
  await expect(page).toHaveURL(SITE);
  expect(sent.at(-1).body.token).toBe("TOKEN");
});

test("an invitation can be declined, and an old one says what to do", async ({ page }) => {
  await answerApi(page, { ...invited("ready"), "POST /invitations/decline": [204] });
  await page.goto("/invitation#TOKEN");
  await page.getByRole("button", { name: "Decline the invitation" }).click();
  await page.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(page.getByRole("heading", { name: "You declined the invitation" })).toBeVisible();
  await page.unrouteAll();
  await answerApi(page, { "POST /invitations/inspect": [410, { code: "link_invalid" }] });
  await page.reload();
  await expect(page.getByRole("heading", { name: "This invitation no longer works" })).toBeVisible();
});

test("the sign-in page shows its preview before it is saved", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, { "PATCH /installation/sign-in-page": [200, {}] });
  await page.goto("/installation/sign-in-page");
  await page.getByLabel("Name").fill("North");
  await page.getByRole("radio", { name: "Centered" }).check();
  await expect(page.getByRole("img", { name: "Preview of the centered sign-in page" })).toContainText("North");
  await page.getByRole("button", { name: "Save changes" }).click();
  await expect(page.getByText(/Saved. People see it/)).toBeVisible();
  expect(sent[0].body).toEqual({
    name: "North",
    layout: "centered",
    sentence: "Structured content for your websites and apps.",
  });
});

test("usage says what is used, and what a full project can still do", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/usage`);
  const row = (name) => page.getByRole("row").filter({ has: page.getByRole("rowheader", { name }) });
  await expect(row("Storage")).toContainText("1.2 GB");
  await expect(row("Storage")).toContainText("No limit");
  await expect(row("Storage").getByRole("img")).toHaveCount(0);
  await expect(row("Requests in one minute")).toContainText("About 410");
  const wide = !(await page.getByText("Limit 20").isVisible());
  await expect(row("Websites").getByRole("img", { name: "Websites: 3 of 20" })).toBeVisible({ visible: wide });
  await expect(page.getByText("ask the person who runs this server for more")).toHaveCount(0);
  await openMenuOnPhone(page);
  await expect(page.getByRole("link", { name: "Usage", exact: true })).toHaveAttribute("aria-current", "page");

  await page.goto("/projects/second-project-a1b2/usage");
  const notes = page.getByRole("status").filter({ hasText: "This project" });
  await expect(notes).toHaveText([
    "This project uses 1.2 GB of 1.2 GB. All files stay. To upload more, delete some first, or ask the person who runs this server for more.",
    "This project has 20 of 20 websites. All of them keep working. To add another one, remove one first, or ask the person who runs this server for more.",
  ]);
  // Above a limit that was lowered later. More requests than now allowed are no lasting state, so no note.
  await page.goto("/projects/unread-project-m3n4/usage");
  await expect(notes).toHaveText([/^This project has 3 of 1 working API keys\./]);
  await expect(row("Requests in one minute").getByRole("img")).toBeVisible({ visible: wide });
  for (const quiet of ["third-project-c3d4", "new-project-g7h8"]) {
    await page.goto(`/projects/${quiet}/usage`);
    await expect(row("Websites")).toBeVisible();
    await expect(notes).toHaveCount(0);
  }
  await expect(row("Requests in one minute")).toContainText("None");
});

test("a full project says so where one thing more is added", async ({ page }) => {
  await signInAs(page, "owner");
  const websites =
    "This project has 20 of 20 websites, so this one was not added. All others keep working. Remove one first, or ask the person who runs this server for more.";
  const keys =
    "This project has 50 of 50 working API keys, so this one was not created. All others keep working. Revoke one first, or ask the person who runs this server for more.";
  await answerApi(page, {
    [`POST ${API}/websites`]: [[409, { code: "limit_reached", message: websites }]],
    [`POST ${API}/keys`]: [[409, { code: "limit_reached", message: keys }]],
  });
  await page.goto(`${SITE}/websites/new`);
  await page.getByLabel("Hostname").fill("shop.example.com");
  await page.getByRole("button", { name: "Add website" }).click();
  await expect(page.getByRole("alert").filter({ hasText: websites })).toBeVisible();
  await expect(page.getByLabel("Hostname")).toHaveValue("shop.example.com");
  await expectNoProblems(page, "limit reached");
  await expectNothingCutOff(page, "limit reached");

  await page.goto(`${SITE}/keys/new`);
  await page.getByLabel("Key name").fill("Shop");
  await page.getByRole("button", { name: "Create key" }).click();
  await expect(page.getByRole("alert").filter({ hasText: keys })).toBeVisible();
});

test("the server owner sets the limits of a project", async ({ page }) => {
  await signInAs(page, "owner");
  const path = "/installation/projects/example-site-7k2m/limits";
  const nothing = { websites: null, keys: null, storage_gb: null, per_minute: null, jobs: null };
  const saved = (own) => [200, { name: "Example site", own: { ...nothing, ...own } }];
  const sent = await answerApi(page, {
    [`PATCH ${path}`]: [
      saved({ storage_gb: 10 }),
      saved({ websites: 1, per_minute: 12000, jobs: 2 }),
      saved({}),
      [403, { code: "step_up_required" }],
    ],
  });
  await page.goto("/installation/projects");
  await expect(page.getByRole("link", { name: "Limits of Fourth project" })).toHaveCount(0);
  const open = () => page.getByRole("link", { name: "Limits of Example site" }).click();
  await open();
  await expect(page).toHaveURL(path);
  await expect(page.getByText("Uses 1.2 GB. The server has no limit.")).toBeVisible();
  await expect(page.getByText("Busiest minute: about 410. The server allows 6,000.")).toBeVisible();
  const save = page.getByRole("button", { name: "Save limits" });
  const field = (name) => page.getByRole("textbox", { name });
  for (const [name, wrong, most] of [
    ["Websites", "0", "500"],
    ["API keys", "501", "500"],
    ["Storage in GB", "1.5", "1,000,000"],
    ["Requests a minute", "many", "1,000,000"],
    ["Work at the same time", "101", "100"],
  ]) {
    await field(name).fill(wrong);
    await save.click();
    await expect(page.getByText(`Enter a whole number from 1 to ${most}, or leave the field empty.`)).toBeVisible();
    await expect(field(name)).toBeFocused();
    await field(name).fill("");
  }
  expect(sent).toEqual([]);

  await field("Storage in GB").fill("10");
  await save.click();
  await expect(page).toHaveURL("/installation/projects");
  await expect(
    page.getByText("Example site may store 10 GB. Everything else uses the values of the server."),
  ).toBeVisible();
  expect(sent[0].body).toEqual({ ...nothing, storage_gb: 10 });

  await open();
  await field("Websites").fill("1");
  await field("Requests a minute").fill("12,000");
  await field("Work at the same time").fill("2");
  await save.click();
  await expect(
    page.getByText(
      "Example site may have 1 website, get 12,000 requests a minute and do 2 things at the same time. Everything else uses",
    ),
  ).toBeVisible();
  expect(sent[1].body).toEqual({ ...nothing, websites: 1, per_minute: 12000, jobs: 2 });

  await open();
  await save.click();
  await expect(page.getByText("Example site uses the values of the server for everything.")).toBeVisible();
  await open();
  await save.click();
  await expect(page).toHaveURL(`/account/security/confirm?at=${encodeURIComponent(path)}`);
});

test("a key can ask as often as its project, and keeps what it had before", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto("/projects/unread-project-m3n4/api");
  await expect(page.getByText("100 requests a minute for each key")).toBeVisible();
  await expect(page.getByText("100 requests a minute for the whole project")).toBeVisible();
  await page.goto("/projects/unread-project-m3n4/keys/new");
  await expect(page.getByLabel("Requests a minute")).toHaveValue("100");
  await expect(page.getByText("From 1 to 100, the limit of this project.")).toBeVisible();

  const path = `/projects/unread-project-m3n4/keys/${id(51)}`;
  const sent = await answerApi(page, { [`PATCH ${path}`]: [[200, { per_minute: 600, networks: [] }]] });
  await page.goto(path);
  await page.getByRole("button", { name: "Save limits" }).click();
  await expect(page.getByText("Saved. The key can send 600 requests a minute")).toBeVisible();
  expect(sent[0].body.per_minute).toBe(600);
});

test("an old check leads to the password page before the limits of a project", async ({ page }) => {
  await signInAs(page, "late");
  await page.goto("/installation/projects/example-site-7k2m/limits");
  await expect(page).toHaveURL(
    `/account/security/confirm?at=${encodeURIComponent("/installation/projects/example-site-7k2m/limits")}`,
  );
});

test("an archived project offers no form for something new", async ({ page }) => {
  await signInAs(page, "owner");
  for (const part of ["types", "content", "roles", "websites", "webhooks", "keys", "apps", "releases"]) {
    await page.goto(`/projects/third-project-c3d4/${part}/new`);
    await expect(page.getByRole("heading", { level: 1 }), part).toHaveText("Nothing can be added here now");
    await expect(page.locator("#content form"), part).toHaveCount(0);
  }
});

test("a refusal of a long form is brought into view", async ({ page }) => {
  await signInAs(page, "owner");
  const refusal = "This project uses 50 of its 50 API keys.";
  await answerApi(page, { [`POST ${API}/keys`]: [409, { code: "limit_reached", message: refusal }] });
  await page.goto(`${SITE}/keys/new`);
  await page.getByLabel("Key name").fill("Website");
  await page.getByRole("button", { name: "Create key" }).scrollIntoViewIfNeeded();
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect(page.getByLabel("Key name")).not.toBeInViewport();
  await page.getByRole("button", { name: "Create key" }).click();
  await expect(page.getByText(refusal)).toBeInViewport({ ratio: 1 });
  await expect(page.getByLabel("Key name")).toHaveValue("Website");
});

test("a hostname with one part gets its own words", async ({ page }) => {
  await signInAs(page, "owner");
  await answerApi(page, {
    [`POST ${API}/websites`]: [422, { code: "invalid_fields", fields: { host: "single_word" } }],
  });
  await page.goto(`${SITE}/websites/new`);
  await page.getByLabel("Hostname").fill("localhost");
  await page.getByRole("button", { name: "Add website" }).click();
  await expect(page.getByText(/^This name has only one part/)).toBeVisible();
  await expect(page.getByLabel("Hostname")).toBeFocused();
});

test("the sidebar of a project stands still, and a menu takes its place on a low screen", async ({
  playwright,
  isMobile,
  baseURL,
}) => {
  test.skip(isMobile, "Phones have a menu instead");
  // Browsers for tests hide their scrollbars. Here they are what matters.
  const channel = process.env.PLAYWRIGHT_CHANNEL;
  const browser = await playwright.chromium.launch({ channel, ignoreDefaultArgs: ["--hide-scrollbars"] });
  const page = await browser.newPage({ baseURL, viewport: { width: 1024, height: 684 } });
  await signInAs(page, "owner");
  await page.goto(SITE);
  const sidebar = page.locator("aside").first();
  const measure = () =>
    sidebar.evaluate((aside) => {
      const parts = [...aside.querySelectorAll("a, button")].map((part) => part.getBoundingClientRect());
      return {
        extra: aside.scrollHeight - aside.clientHeight,
        below: Math.max(...parts.map(({ bottom }) => bottom)) - innerHeight,
        beside: Math.max(...parts.map(({ right }) => right)) - aside.getBoundingClientRect().right,
      };
    });
  for (const width of ["248px", "64px"]) {
    if (width === "64px") await page.getByRole("button", { name: "Wide sidebar" }).click();
    await expect(sidebar).toHaveCSS("width", width);
    const { extra, below, beside } = await measure();
    expect(extra, width).toBe(0);
    expect(below, width).toBeLessThanOrEqual(0);
    expect(beside, width).toBeLessThanOrEqual(0);
  }
  await page.setViewportSize({ width: 1024, height: 600 });
  await expect(sidebar).toBeHidden();
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await expect(page.locator("#phone-menu").getByRole("link", { name: "Activity" })).toBeVisible();
  await browser.close();
});
