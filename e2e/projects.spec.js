import { expect, test } from "@playwright/test";

import {
  answerApi,
  expectNoProblems,
  expectNothingCutOff,
  openMenuOnPhone,
  signInAs,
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
  [SITE]: "Example site",
  "/projects/new-project-g7h8": "New project",
  "/projects/second-project-a1b2": "Second project",
  "/projects/third-project-c3d4": "Third project",
  "/projects/fourth-project-e5f6": "This project is suspended",
  "/projects/codes-project-k1l2": "Turn on two-step codes to open this project",
  "/projects/no-such-project": "There is nothing here",
  "/projects/second-project-a1b2/keys": "You cannot open API keys",
  "/projects/long-project-i9j0/general": "General",
  "/projects/third-project-c3d4/general": "General",
  [`${SITE}/general?ask=delete`]: "General",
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
  [`${SITE}/environments`]: "Environments",
  [`${SITE}/keys`]: "API keys",
  "/projects/new-project-g7h8/keys": "API keys",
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

test("a project is created, and problems stand at their field", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    "POST /projects": [
      [422, { code: "invalid_fields", fields: { name: "required", website: "full_address" } }],
      [403, { code: "two_step_required" }],
      [201, { slug: "new-project-g7h8", name: "New project" }],
    ],
  });
  await page.goto("/projects/new");
  await page.getByLabel("Hostname").fill("https://www.example.com/blog");
  const create = page.getByRole("button", { name: "Create project" });
  await create.click();
  await expect(page.getByText("Type a name for the project.")).toBeVisible();
  await expect(page.getByText(/This is a full address/)).toBeVisible();
  await expect(page.locator("[data-summary]")).toBeFocused();
  await page.getByLabel("Project name").fill("New project");
  await page.getByLabel("Hostname").fill("");
  await create.click();
  await expect(page.getByRole("link", { name: "Set them up" })).toBeVisible();
  await create.click();
  await expect(page).toHaveURL("/projects/new-project-g7h8");
  await expect(page.getByText("New project is ready, and you are its owner.")).toBeVisible();
  expect(sent.map(({ body }) => body)).toEqual([
    { name: "", website: "https://www.example.com/blog" },
    { name: "New project", website: null },
    { name: "New project", website: null },
  ]);
});

test("the navigation lists only what the role allows", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto("/projects/second-project-a1b2");
  await openMenuOnPhone(page);
  const names = page.getByRole("navigation", { name: "Main" }).filter({ visible: true }).getByRole("link");
  await expect(names).toHaveText(["Overview", "Content", "Planned", "Media"]);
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
    "API keys",
    "Webhooks",
    "Apps",
    "Members",
    "Invitations",
    "Roles",
    "General",
    "Activity",
  ]);
  await expect(names.filter({ hasText: "Overview" })).toHaveAttribute("aria-current", "page");
});

test("someone who does not run the server sees none of its pages", async ({ page }) => {
  await signInAs(page, "member");
  for (const path of ["/installation/projects", "/installation/sign-in-page"]) {
    const answer = await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Page not found");
    expect([200, 404]).toContain(answer.status());
  }
  await page.goto("/projects");
  await openMenuOnPhone(page);
  await expect(page.getByRole("link", { name: "Server projects" })).toHaveCount(0);
});

test("the picker leads from one project to another", async ({ page }) => {
  await signInAs(page, "owner");
  await page.goto(`${SITE}/members`);
  await page.getByRole("button", { name: /Project:/ }).click();
  await expectNoProblems(page, "open picker");
  await page.getByRole("menuitem", { name: "Second project" }).click();
  await expect(page).toHaveURL("/projects/second-project-a1b2");
});

test("deleting asks for the name, and for the password when the last check is old", async ({ page }) => {
  await signInAs(page, "owner");
  const sent = await answerApi(page, {
    [`DELETE ${API}`]: [
      [422, { code: "invalid_fields", fields: { name: "other_name" } }],
      [200, { erase_at: "2027-01-28T09:30:00Z" }],
    ],
  });
  await page.goto(`${SITE}/general`);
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
  await page.goto(`${SITE}/general`);
  await page.getByRole("button", { name: "Archive project" }).click();
  await page.getByRole("button", { name: "Archive project" }).click();
  await expect(page).toHaveURL(/confirm\?at=/);
  // A full load, and the form works only after it.
  await page.waitForLoadState();
  await page.getByLabel("Password", { exact: true }).fill("four quiet painted lanterns");
  await page.getByLabel("6-digit code").fill("123456");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page).toHaveURL(`${SITE}/general?ask=archive`);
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
  await page.getByRole("button", { name: "Leave Example site" }).click();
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
  await answerApi(page, { [`POST ${API}/websites/${id(40)}/check`]: [202, {}] });
  await page.goto(`${SITE}/websites/${id(40)}`);
  await expect(page.getByText("_rushwork-challenge.www", { exact: true })).toBeVisible();
  await expect(page.getByText("_rushwork-challenge.www.example.com", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Check again" }).first().click();
  await expect(page.getByRole("button", { name: "Checking..." })).toBeVisible();
  await page.goto(`${SITE}/websites/${id(44)}`);
  await expect(page.getByRole("button", { name: "Get a new record" })).toBeVisible();
  await expect(page.getByText("DNS record", { exact: true })).toHaveCount(0);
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
