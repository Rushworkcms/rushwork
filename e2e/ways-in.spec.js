import { expect } from "@playwright/test";

import { answerApi, CENTERED, signInAs, test, watchForProblems } from "./helpers.js";

const START = "POST /auth/passkeys/sign-in/start";
const FINISH = "POST /auth/passkeys/sign-in";
const GET = [200, { options: { challenge: "AAAA", rpId: "cms.example.com", allowCredentials: [] } }];
const CREATE = [
  200,
  {
    options: {
      challenge: "AAAA",
      rp: { name: "Rushwork", id: "cms.example.com" },
      user: { id: "AAAA", name: "you@example.com", displayName: "You" },
      pubKeyCredParams: [{ type: "public-key", alg: -7 }],
    },
  },
];
const LAPTOP = "0199f000-0000-7000-8000-000000000071";

const heading = (page, name) => page.getByRole("heading", { level: 1, name, exact: true });
const alert = (page) => page.getByRole("main").getByRole("alert");
const news = (page) => page.getByRole("main").getByRole("status").first();
const button = (page, name) => page.getByRole("button", { name, exact: true });

/** Browsers offer no passkeys at an address without a name, so the device is played here. "ok" or the name of an error. */
const giveDevice = (page, answers) =>
  page.addInitScript((planned) => {
    const next = async () => {
      const answer = planned.length > 1 ? planned.shift() : planned[0];
      if (answer !== "ok") throw new DOMException("Refused.", answer);
      return { toJSON: () => ({ id: "from-the-device" }) };
    };
    navigator.credentials.get = next;
    navigator.credentials.create = next;
  }, answers);

test("a passkey signs in without a password and goes on", async ({ page }) => {
  const problems = watchForProblems(page);
  await giveDevice(page, ["NotAllowedError", "ok"]);
  const sent = await answerApi(page, {
    [START]: GET,
    [FINISH]: [
      [401, { code: "passkey_refused" }],
      [200, {}],
    ],
  });
  await page.goto("/sign-in?next=/account/devices");
  await button(page, "Sign in with a passkey").click();
  await expect(alert(page)).toContainText("No passkey was used.");
  expect(sent).toHaveLength(1);
  await button(page, "Sign in with a passkey").click();
  await expect(alert(page)).toContainText("This passkey does not open an account here.");
  await signInAs(page, "owner");
  await button(page, "Sign in with a passkey").click();
  await expect(page).toHaveURL("http://127.0.0.1:3100/account/devices");
  expect(sent.at(-1).body).toEqual({ credential: { id: "from-the-device" } });
  expect(problems.filter((text) => !text.includes("401"))).toEqual([]);
});

test("a browser without passkeys and a server that says wait are explained", async ({ page }) => {
  await answerApi(page, { [START]: [429, { code: "too_many", retry_after_seconds: 100 }] });
  await page.goto("/sign-in");
  await button(page, "Sign in with a passkey").click();
  await expect(alert(page)).toHaveText("Too many sign-ins from your network. Try again in 2 minutes.");
  await page.evaluate(() => delete window.PublicKeyCredential);
  await button(page, "Sign in with a passkey").click();
  await expect(alert(page)).toContainText("This browser cannot use passkeys here.");
});

test("a provider opens in this window and gets the next page", async ({ page }) => {
  await page.route("https://accounts.google.com/**", (route) => route.fulfill({ body: "the provider" }));
  const sent = await answerApi(page, {
    "POST /auth/providers/google/start": [200, { address: "https://accounts.google.com/test" }],
  });
  await page.goto("/sign-in?next=/account/devices");
  await expect(button(page, "Continue with GitHub")).toBeVisible();
  await button(page, "Continue with Google").click();
  await expect(page).toHaveURL("https://accounts.google.com/test");
  expect(sent[0].body).toEqual({ next: "/account/devices" });
});

test("only the ways that work are offered", async ({ page }) => {
  const others = page.getByRole("group", { name: "Other ways to sign in" });
  // The token of the invitation stands after the # sign and would not survive the way to another site.
  await page.goto("/sign-in?next=/invitation#a-token");
  await expect(others.getByRole("button")).toHaveText([/Sign in with a passkey/]);
  await page.goto(`${CENTERED}/sign-in`);
  await expect(others).toHaveCount(0);
});

test("coming back from a provider ends in the Studio, at the code or with a reason", async ({ page }) => {
  for (const [problem, text] of [
    ["not_connected", "This Google account does not open an account here."],
    ["cancelled", "Google did not confirm who you are."],
    ["refused", "The answer from Google could not be checked."],
    ["over", "took longer than 10 minutes"],
  ]) {
    await page.goto(`/sign-in?problem=${problem}&provider=google&next=%2Fprojects`);
    await expect(alert(page)).toContainText(text);
  }
  // Nothing from the address is shown as it is.
  for (const address of ["problem=toString&provider=constructor", "problem=constructor&provider=google"]) {
    await page.goto(`/sign-in?${address}`);
    await expect(heading(page, "Sign in")).toBeVisible();
    await expect(alert(page)).toHaveCount(0);
  }

  const sent = await answerApi(page, { "POST /auth/mfa/totp/verify": [200, {}] });
  await page.goto("/sign-in?step=code&next=%2Faccount%2Fdevices");
  await expect(heading(page, "Enter your code")).toBeVisible();
  await signInAs(page, "owner");
  await page.getByLabel("6-digit code", { exact: true }).fill("123456");
  await button(page, "Continue").click();
  await expect(page).toHaveURL("http://127.0.0.1:3100/account/devices");
  expect(sent).toHaveLength(1);

  await page.goto("/sign-in?next=%2Faccount%2Factivity");
  await expect(page).toHaveURL("http://127.0.0.1:3100/account/activity");
  await page.goto("/sign-in?next=https%3A%2F%2Fevil.example");
  await expect(page).toHaveURL(/^http:\/\/127\.0\.0\.1:3100\//);
});

test("a passkey is added with a name, and removed in its row", async ({ page }) => {
  const problems = watchForProblems(page);
  await signInAs(page, "owner");
  await giveDevice(page, ["InvalidStateError", "ok"]);
  const sent = await answerApi(page, {
    "POST /account/passkeys/start": CREATE,
    "POST /account/passkeys": [204],
    [`DELETE /account/passkeys/${LAPTOP}`]: [204],
  });
  await page.goto("/account/security");
  await button(page, "Add a passkey").click();
  const name = page.getByLabel("Name", { exact: true });
  await expect(name).toBeFocused();
  await button(page, "Add passkey").click();
  await expect(name).toHaveAccessibleDescription(/Type a name for the passkey\./);
  expect(sent).toHaveLength(0);
  await name.fill("My phone");
  await button(page, "Add passkey").click();
  await expect(alert(page)).toHaveText("This device already has a passkey for your account.");
  await button(page, "Add passkey").click();
  await expect(news(page)).toContainText("Your passkey is added.");
  expect(sent.at(-1).body).toEqual({ name: "My phone", credential: { id: "from-the-device" } });

  await button(page, "Remove My laptop").click();
  const question = page.getByRole("group", { name: "Remove My laptop?" });
  await expect(button(question, "Cancel")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(button(page, "Remove My laptop")).toBeFocused();
  await button(page, "Remove My laptop").click();
  await button(question, "Remove passkey").click();
  await expect(news(page)).toContainText("My laptop is removed.");
  expect(problems).toEqual([]);
});

test("accounts are connected and disconnected in place", async ({ page }) => {
  await signInAs(page, "owner");
  await page.route("https://github.com/**", (route) => route.fulfill({ body: "the provider" }));
  const sent = await answerApi(page, {
    "DELETE /account/connected-accounts/0199f000-0000-7000-8000-000000000072": [204],
    "POST /account/connected-accounts/github/start": [200, { address: "https://github.com/test" }],
  });
  await page.goto("/account/security?connected=google");
  await expect(news(page)).toContainText("Google is connected.");
  await expect(page.getByText("you@example.com. Connected")).toBeVisible();
  await button(page, "Disconnect Google").click();
  await expect(page.getByText("Google is connected.")).toHaveCount(0);
  await button(page.getByRole("group", { name: "Disconnect Google?" }), "Disconnect Google").click();
  await expect(news(page)).toContainText("Google is disconnected.");
  await page.goto("/account/security?problem=taken&provider=github");
  await expect(alert(page)).toContainText("This GitHub account is connected to an account already");
  await button(page, "Connect GitHub").click();
  await button(page, "Go to GitHub").click();
  await expect(page).toHaveURL("https://github.com/test");
  expect(sent).toHaveLength(2);
});

test("an old check is renewed with a passkey, and the question is open again", async ({ page }) => {
  await signInAs(page, "late");
  await giveDevice(page, ["ok"]);
  const sent = await answerApi(page, {
    "POST /auth/passkeys/step-up/start": GET,
    "POST /auth/passkeys/step-up": [[410, { code: "attempt_over" }], [204]],
  });
  await page.goto("/account/security");
  await button(page, "Remove My laptop").click();
  await expect(page).toHaveURL(/\/account\/security\/confirm\?at=/);
  await expect(page.getByText("This change affects how you sign in")).toBeVisible();
  await button(page, "Use a passkey").click();
  await expect(alert(page)).toHaveText("That took longer than 5 minutes. Try again.");
  await signInAs(page, "owner");
  await button(page, "Use a passkey").click();
  await expect(page.getByRole("group", { name: "Remove My laptop?" })).toBeVisible();
  expect(sent.at(-1).body).toEqual({ credential: { id: "from-the-device" } });

  await signInAs(page, "late");
  await page.goto("/account/security?open=passkey");
  await button(page, "Add a passkey").click();
  await expect(page).toHaveURL(/\/confirm\?for=passkey$/);
  // Somebody without a passkey is not offered one here.
  await signInAs(page, "plainlate");
  await page.goto("/account/security/confirm?for=app");
  await expect(button(page, "Use a passkey")).toHaveCount(0);
  await page.goto("/account/security");
  await expect(page.getByRole("heading", { name: "Passkeys" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Connected accounts" })).toHaveCount(0);
});
