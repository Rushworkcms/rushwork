import { defineConfig, devices } from "@playwright/test";

// Tests run against the production build, because the page policy is stricter there than in development.
export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  // The longest tests check one page in both themes at six widths.
  timeout: 60_000,
  forbidOnly: Boolean(process.env.CI),
  reporter: process.env.CI ? "github" : "list",
  use: { baseURL: "http://127.0.0.1:3100", trace: process.env.CI ? "retain-on-failure" : "off" },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"], channel: process.env.PLAYWRIGHT_CHANNEL } },
    { name: "phone", use: { ...devices["Pixel 7"], channel: process.env.PLAYWRIGHT_CHANNEL } },
  ],
  webServer: [
    { command: "node e2e/fake-api.mjs", port: 8100, reuseExistingServer: !process.env.CI },
    // One Studio for each kind of installation. See e2e/fake-api.mjs.
    ...Object.entries({ 3100: "", 3101: "/centered", 3102: "/new", 3103: "/down" }).map(([port, place]) => ({
      command: `npx next start --hostname 127.0.0.1 --port ${port}`,
      port: Number(port),
      reuseExistingServer: !process.env.CI,
      env: { RUSHWORK_API_URL: `http://127.0.0.1:8100${place}`, RUSHWORK_MEDIA_ORIGINS: "http://127.0.0.1:8100" },
    })),
  ],
});
