import { expect, test, type Page } from "@playwright/test";
import {
  IPHONE_17_PRO_VIEWPORT,
  assertMobileGeometry,
  inspectMobileGeometry,
  setDeviceInsets,
} from "./geometry_assertions";
import { installMockMobileHost, type MockMobileHostOptions } from "./mock_mobile_host";

async function bootMobileApp(page: Page, options: MockMobileHostOptions = {}) {
  await installMockMobileHost(page, options);
  await page.goto("/", { waitUntil: "domcontentloaded" });
  await setDeviceInsets(page, {
    insetTop: options.insetTop ?? IPHONE_17_PRO_VIEWPORT.insetTop,
    insetBottom: options.insetBottom ?? IPHONE_17_PRO_VIEWPORT.insetBottom,
    keyboardHeight: options.keyboardHeight ?? 0,
  });
}

async function checkScreen(
  page: Page,
  snapshotName: string,
  options: Parameters<typeof assertMobileGeometry>[1] = {},
) {
  await assertMobileGeometry(page, { screenName: snapshotName, ...options });
  await expect(page).toHaveScreenshot(`${snapshotName}.png`);
}

test.describe("Mobile iOS WebKit Geometry — Auth Flow", () => {
  test("Sign in, Register, and Server picker screens", async ({ page }) => {
    await bootMobileApp(page, { signedIn: false });

    // 1. Sign in screen
    await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
    await checkScreen(page, "auth-sign-in");

    // 1b. Focused email input stays clear of keyboard (--keyboard-h: 336px)
    const emailInput = page.locator('input[type="email"]').first();
    await emailInput.focus();
    await setDeviceInsets(page, { keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight });
    const emailBox = await emailInput.boundingBox();
    expect(emailBox).not.toBeNull();
    expect(emailBox!.y + emailBox!.height).toBeLessThanOrEqual(
      IPHONE_17_PRO_VIEWPORT.height - IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight + 1,
    );
    await setDeviceInsets(page, { keyboardHeight: 0 });

    // 2. Register screen
    await page.getByRole("button", { name: "Create an account" }).click();
    await expect(page.getByRole("heading", { name: "Create an account" })).toBeVisible();
    await checkScreen(page, "auth-register");

    // Go back to Sign in
    await page.getByRole("button", { name: "Sign in" }).first().click();
    await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();

    // 3. Server picker screen
    await page.getByRole("button", { name: "Change" }).click();
    await expect(page.getByRole("heading", { name: "Server", exact: true })).toBeVisible();
    await checkScreen(page, "auth-server-picker");
  });
});

test.describe("Mobile iOS WebKit Geometry — Spaces, Settings, and Chat", () => {
  test("SpacesScreen + SpaceScreen and SpaceSettingsScreen", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true });

    // 1. Spaces + SpaceScreen
    await expect(page.getByRole("heading", { name: "Misty Studio" })).toBeVisible();
    await expect(page.getByRole("button", { name: "general", exact: true })).toBeVisible();
    await checkScreen(page, "spaces-and-space");

    // 2. Open Space actions menu -> Space settings
    await page.getByRole("button", { name: "Misty Studio actions" }).click();
    await expect(page.getByRole("menuitem", { name: "Space settings" })).toBeVisible();
    await page.getByRole("menuitem", { name: "Space settings" }).click();
    await expect(page.getByRole("heading", { name: "Misty Studio settings" })).toBeVisible();
    await checkScreen(page, "space-settings");

    // 2b. Space settings -> People & join requests sub-page
    await page.getByRole("button", { name: /People & join requests/i }).click();
    await expect(page.getByRole("heading", { name: "People" })).toBeVisible();
    await checkScreen(page, "space-settings-people");
  });

  test("ChannelScreen (default and keyboard open)", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true });

    await expect(page.getByRole("button", { name: "general", exact: true })).toBeVisible();
    await page.getByRole("button", { name: "general", exact: true }).click();
    await expect(
      page.getByText("Safe-area insets look sharp on iPhone 17 Pro."),
    ).toBeVisible();
    await checkScreen(page, "channel-screen");

    // Focus composer with keyboard open (--keyboard-h: 336px)
    const composer = page.locator("textarea, [contenteditable='true']").first();
    if (await composer.isVisible()) {
      await composer.focus();
      await setDeviceInsets(page, { keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight });
      await checkScreen(page, "channel-screen-keyboard", {
        keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight,
      });
      await setDeviceInsets(page, { keyboardHeight: 0 });
    }
  });
});

test.describe("Mobile iOS WebKit Geometry — AgentChannelScreen", () => {
  test("AgentChannelScreen unlocked (default, keyboard open, and Threads sheet)", async ({
    page,
  }) => {
    await bootMobileApp(page, { signedIn: true, onlineComputer: true });

    await expect(page.getByRole("button", { name: "iOS Builder", exact: true })).toBeVisible();
    await page.getByRole("button", { name: "iOS Builder", exact: true }).click();
    await expect(page.getByText("Remote host: Ava's MacBook Pro")).toBeVisible();
    await checkScreen(page, "agent-channel-unlocked");

    // Open keyboard while composer is visible
    const composer = page.locator("textarea, [contenteditable='true']").first();
    if (await composer.isVisible()) {
      await composer.focus();
      await setDeviceInsets(page, { keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight });
      await checkScreen(page, "agent-channel-unlocked-keyboard", {
        keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight,
      });
      await setDeviceInsets(page, { keyboardHeight: 0 });
    }

    // Open Threads sheet
    await page.getByRole("button", { name: "Threads" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await checkScreen(page, "agent-channel-threads-sheet");
  });

  test("AgentChannelScreen locked + Remote host sheet", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true, onlineComputer: false });

    await expect(page.getByRole("button", { name: "iOS Builder", exact: true })).toBeVisible();
    await page.getByRole("button", { name: "iOS Builder", exact: true }).click();
    await expect(page.getByRole("button", { name: "Choose remote computer" }).first()).toBeVisible();
    await checkScreen(page, "agent-channel-locked");

    // Open remote host sheet
    await page.getByRole("button", { name: "Choose remote computer" }).first().click();
    const hostDialog = page.getByRole("dialog");
    await expect(hostDialog).toBeVisible();
    await expect(hostDialog.getByRole("radio").first()).toBeVisible();
    await checkScreen(page, "agent-channel-host-sheet");
  });
});

test.describe("Mobile iOS WebKit Geometry — Search, Computers, You", () => {
  test("SearchScreen (idle and with query results)", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true });

    await page.getByRole("tab", { name: "Search" }).click();
    await expect(page.getByRole("heading", { name: "Search" })).toBeVisible();
    await checkScreen(page, "search-screen");

    const searchInput = page.getByRole("searchbox", { name: "Search" });
    await searchInput.fill("general");
    await expect(page.getByRole("region", { name: "Channels" })).toBeVisible();
    await checkScreen(page, "search-screen-results");
  });

  test("ComputersScreen and ComputerDetailScreen", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true, onlineComputer: true });

    await page.getByRole("tab", { name: "Computers" }).click();
    await expect(page.getByRole("heading", { name: "Computers", exact: true })).toBeVisible();
    await expect(page.getByText("Ava's MacBook Pro")).toBeVisible();
    await checkScreen(page, "computers-screen");

    await page.getByText("Ava's MacBook Pro").click();
    await expect(page.getByText("Refresh live status")).toBeVisible();
    await checkScreen(page, "computer-detail-screen");
  });

  test("YouScreen, sub-pages, and Sign-out confirmation sheet", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true });

    await page.getByRole("tab", { name: "You" }).click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();
    await checkScreen(page, "you-screen");

    // Sub-page: Profile
    await page.getByRole("button", { name: /^Profile/ }).click();
    await expect(page.getByRole("heading", { name: "Profile" })).toBeVisible();
    await checkScreen(page, "you-profile");
    await page.getByRole("button", { name: /Back|You/i }).first().click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();

    // Sub-page: Security (Two-factor & password)
    await page.getByRole("button", { name: /Two-factor & password/ }).click();
    await expect(page.getByRole("heading", { name: "Security" })).toBeVisible();
    await checkScreen(page, "you-security");
    await page.getByRole("button", { name: /Back|You/i }).first().click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();

    // Sub-page: Devices & sessions
    await page.getByRole("button", { name: /Devices & sessions/ }).click();
    await expect(page.getByRole("heading", { name: "Devices & sessions" })).toBeVisible();
    await checkScreen(page, "you-sessions");
    await page.getByRole("button", { name: /Back|You/i }).first().click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();

    // Custom status sheet with keyboard open (--keyboard-h: 336px)
    await page.getByRole("button", { name: "Set" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    const statusInput = page.getByRole("dialog").locator("input").first();
    await statusInput.focus();
    await setDeviceInsets(page, { keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight });
    await checkScreen(page, "you-custom-status-sheet-keyboard", {
      keyboardHeight: IPHONE_17_PRO_VIEWPORT.keyboardOpenHeight,
    });
    await setDeviceInsets(page, { keyboardHeight: 0 });
    await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("dialog")).toBeHidden();

    // Sign-out confirmation sheet
    await page.getByRole("button", { name: "Sign out" }).click();
    const signOutDialog = page.getByRole("dialog");
    await expect(signOutDialog).toBeVisible();
    await expect(signOutDialog.getByText("Sign out of Misty?")).toBeVisible();
    await expect(signOutDialog.getByRole("button", { name: "Sign out" })).toBeVisible();
    await checkScreen(page, "you-sign-out-sheet");
  });
});

test.describe("Mobile iOS WebKit Geometry — Bug-Injection Self-Verification", () => {
  test("fails geometry assertion when a header button sits under --inset-top", async ({ page }) => {
    await bootMobileApp(page, { signedIn: false });
    await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();

    // Inject a simulated inset bug: a visible button sitting at top: 10px while --inset-top is 59px.
    await page.evaluate(() => {
      const btn = document.createElement("button");
      btn.id = "injected-inset-bug";
      btn.textContent = "Buggy Header Action";
      btn.style.position = "fixed";
      btn.style.top = "10px";
      btn.style.left = "16px";
      btn.style.width = "160px";
      btn.style.height = "44px";
      btn.style.zIndex = "9999";
      document.body.appendChild(btn);
    });

    const report = await inspectMobileGeometry(page, {
      screenName: "bug-injection-inset-top",
    });

    expect(
      report.violations.some(
        (v) => v.kind === "under-inset-top" && v.message.includes("#injected-inset-bug"),
      ),
      `Expected under-inset-top violation for #injected-inset-bug, got: ${JSON.stringify(report.violations)}`,
    ).toBe(true);
  });
});
