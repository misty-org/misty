import { defineConfig, devices } from "@playwright/test";

const MOBILE_PORT = Number(process.env.MISTY_MOBILE_DEV_PORT ?? 5175);
const BASE_URL = `http://127.0.0.1:${MOBILE_PORT}`;

export default defineConfig({
  testDir: "./tests/mobile-geometry",
  snapshotPathTemplate: "{testDir}/__snapshots__/{arg}{ext}",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 45_000,
  expect: {
    timeout: 20_000,
    toHaveScreenshot: {
      maxDiffPixelRatio: 0.02,
      animations: "disabled",
    },
  },
  reporter: [["list"]],
  use: {
    browserName: "webkit",
    baseURL: BASE_URL,
    viewport: { width: 393, height: 852 },
    deviceScaleFactor: 3,
    hasTouch: true,
    isMobile: true,
    userAgent: devices["iPhone 15 Pro"].userAgent,
    colorScheme: "dark",
    reducedMotion: "reduce",
    actionTimeout: 10_000,
    trace: "retain-on-failure",
  },
  projects: [
    {
      name: "iphone-17-pro-webkit",
      use: {
        browserName: "webkit",
      },
    },
  ],
  webServer: {
    command: "npm run dev:mobile",
    url: BASE_URL,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
    stdout: "pipe",
    stderr: "pipe",
  },
});
