import { expect, test, type Page } from "@playwright/test";
import {
  IPHONE_17_PRO_VIEWPORT,
  assertMobileGeometry,
  inspectMobileGeometry,
  setDeviceInsets,
} from "./geometry_assertions";
import { installMockMobileHost, MOCK_SPACES, type MockMobileHostOptions } from "./mock_mobile_host";

async function bootMobileApp(page: Page, options: MockMobileHostOptions = {}) {
  await installMockMobileHost(page, options);
  await page.goto("/", { waitUntil: "domcontentloaded" });
  await setDeviceInsets(page, {
    insetTop: options.insetTop ?? IPHONE_17_PRO_VIEWPORT.insetTop,
    insetBottom: options.insetBottom ?? IPHONE_17_PRO_VIEWPORT.insetBottom,
    keyboardHeight: options.keyboardHeight ?? 0,
  });
  if (options.signedIn && !options.work) await page.getByRole("tab", { name: "Chats" }).tap();
}

async function checkScreen(
  page: Page,
  snapshotName: string,
  options: Parameters<typeof assertMobileGeometry>[1] = {},
) {
  await assertMobileGeometry(page, { screenName: snapshotName, ...options });
  await expect(page).toHaveScreenshot(`${snapshotName}.png`);
}

test("Work opens first with desktop groups and an icon-only bar", async ({ page }, testInfo) => {
  await bootMobileApp(page, { signedIn: true, work: true });
  const work = page.getByRole("tab", { name: "Work" });
  await expect(work).toHaveAttribute("aria-selected", "true");
  await expect(work.locator(".lucide-panels-top-left")).toBeVisible();
  const places = page.getByRole("tablist", { name: "Places" });
  await expect(places).toHaveText("");
  await expect(places.getByRole("tab")).toHaveCount(3);
  await expect(page.getByText("misty-ui", { exact: true })).toBeVisible();
  await expect(page.getByText("Codex", { exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Activity 2" })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath("work.png") });
  await page.getByRole("button", { name: "Move Bots up" }).tap();
  await expect(page.locator("[data-sidebar-section]").nth(1)).toHaveAttribute(
    "data-sidebar-section",
    "bots",
  );
  await page.getByRole("button", { name: "Move Bots down" }).tap();
  await page.getByRole("tab", { name: "Chats" }).tap();
  await expect(page.getByRole("tab", { name: "Chats" })).toHaveAttribute("aria-selected", "true");
  await work.tap();
  await expect(page.getByText("Codex", { exact: true })).toBeVisible();
});

test("Tasks uses the desktop list and opens the selected task", async ({ page }, testInfo) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await bootMobileApp(page, { signedIn: true, work: true, tasks: true });
  const tab = page.getByRole("tab", { name: "Tasks" });
  await expect(tab.locator(".lucide-list")).toBeVisible();
  await tab.tap();
  const row = page.getByRole("button", { name: /Check mobile spacing/ });
  await expect(row).toBeVisible({ timeout: 5000 });
  for (const width of [320, 393, 430]) {
    await page.setViewportSize({ width, height: 852 });
    await page.screenshot({ path: testInfo.outputPath("tasks-" + width + ".png"), scale: "css" });
    const main = page.getByRole("main", { name: "Tasks" });
    const title = main.getByText("Tasks", { exact: true });
    await expect
      .poll(() => title.evaluate((el) => el.scrollWidth - el.clientWidth))
      .toBeLessThanOrEqual(1);
    const picker = await main.getByRole("combobox", { name: "Space" }).boundingBox();
    expect(picker).not.toBeNull();
    expect(Math.abs(width - picker!.width - 2 * picker!.x)).toBeLessThan(2);
    expect(picker!.y).toBeGreaterThan(IPHONE_17_PRO_VIEWPORT.insetTop);
    const create = await main.getByRole("button", { name: "New board" }).boundingBox();
    expect(create).not.toBeNull();
    expect(Math.abs(create!.x + create!.width - picker!.x - picker!.width)).toBeLessThan(4);
    expect(await main.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  }
  await page.setViewportSize({ width: 393, height: 852 });
  const search = page.getByPlaceholder("Search tasks");
  await search.fill("unrelated");
  await expect(row).toHaveCount(0);
  await search.fill("spacing");
  await expect(row).toBeVisible();
  await search.fill("");
  await row.tap();
  await expect(page.getByText("Verify the safe area").first()).toBeVisible({ timeout: 5000 });
  await page.screenshot({ path: testInfo.outputPath("task-detail.png"), scale: "css" });
  await page.getByRole("button", { name: "Close", exact: true }).last().tap();
  await page.getByRole("button", { name: "Back", exact: true }).tap();
  await expect(row).toBeVisible();
  await page.getByLabel("Space", { exact: true }).tap();
  await page.getByText("Misty Studio", { exact: true }).last().tap();
  await expect(page.getByLabel("Project", { exact: true })).toBeVisible({ timeout: 3000 });
  await page.screenshot({ path: testInfo.outputPath("task-filter.png"), scale: "css" });
  await page.getByRole("button", { name: "New task", exact: true }).tap();
  await expect(page.getByPlaceholder("Task title")).toBeVisible({ timeout: 3000 });
  await page.screenshot({ path: testInfo.outputPath("task-new.png"), scale: "css" });
  expect(errors).toEqual([]);
});

test("Tasks opens board creation and Devices remains accessible under You", async ({
  page,
}, testInfo) => {
  await bootMobileApp(page, { signedIn: true, work: true, tasks: true });
  await page.getByRole("tab", { name: "You" }).tap();
  await page.getByRole("button", { name: /^Devices( View)?$/ }).tap();
  await expect(page.getByRole("button", { name: "Refresh devices" })).toBeVisible();
  await page.getByRole("button", { name: "Back", exact: true }).tap();
  await page.getByRole("tab", { name: "Tasks" }).tap();
  await page.getByRole("button", { name: "New board" }).tap();
  await expect(page.getByRole("dialog").last()).toContainText("New project", { timeout: 4000 });
  await page.screenshot({ path: testInfo.outputPath("task-board.png"), scale: "css" });
});

test("Top bar opens You and Search and preserves the current chat", async ({ page }, info) => {
  await bootMobileApp(page, { signedIn: true, work: true, chats: true });
  const top = page.getByRole("tablist", { name: "Account and search" });
  const profile = top.getByRole("tab", { name: "You" });
  const search = top.getByRole("tab", { name: "Search" });
  const chats = page.getByRole("tab", { name: "Chats" });
  await expect(profile.locator('[data-slot="avatar"]')).toBeVisible();
  await expect(search.locator("svg")).toBeVisible();
  await chats.tap();
  await page.getByText("design-crit", { exact: true }).tap();
  const message = page.getByText("Safe-area insets look sharp on iPhone 17 Pro.").first();
  await expect(message).toBeVisible();
  await search.tap();
  await expect(page.getByRole("combobox", { name: "Search" })).toBeVisible();
  await expect(top).toBeHidden();
  await expect(page.getByRole("dialog", { name: "Search" })).toBeVisible();
  await page.screenshot({ path: info.outputPath("search.png"), scale: "css" });
  await page.getByRole("button", { name: "Cancel", exact: true }).tap();
  await expect(message).toBeVisible();
  await profile.tap();
  await expect(profile).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await expect(page.getByRole("heading", { name: "You" })).toBeVisible();
  await chats.tap();
  await expect(message).toBeVisible();
  await expect(top).toBeVisible();
});

test("Space switcher has no desktop outline inside its action sheet", async ({ page }, info) => {
  await bootMobileApp(page, { signedIn: true, work: true, chats: true });
  await page.getByRole("tab", { name: "Chats" }).tap();
  await page.getByRole("button", { name: /Switch Space,/ }).tap();
  const menu = page.locator('[data-slot="action-sheet-page"]:visible');
  await expect(menu).toBeVisible({ timeout: 4000 });
  await expect(menu).toHaveCSS("outline-style", "none");
  await expect(menu).toHaveCSS("border-top-width", "0px");
  await page.screenshot({ path: info.outputPath("picker.png"), scale: "css" });
  await page.getByRole("button", { name: "Cancel", exact: true }).tap();
  await expect(menu).toHaveCount(0);
});

test("Chats shares desktop navigation, DMs, channels and the voice lobby", async ({
  page,
}, info) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await bootMobileApp(page, { signedIn: true, work: true, chats: true });
  const chats = page.getByRole("tab", { name: "Chats" });
  await expect(chats.locator(".lucide-messages-square")).toBeVisible({ timeout: 6000 });
  await chats.tap();
  await expect(page.getByText("design-crit", { exact: true })).toBeVisible({ timeout: 4000 });
  for (const width of [320, 393, 430]) {
    await page.setViewportSize({ width, height: 852 });
    const top = page.getByRole("tablist", { name: "Account and search" });
    const left = (await top.getByRole("tab", { name: "You" }).boundingBox())!;
    const right = (await top.getByRole("tab", { name: "Search" }).boundingBox())!;
    expect(left.y).toBeGreaterThanOrEqual(IPHONE_17_PRO_VIEWPORT.insetTop);
    expect(left.x).toBeLessThan(20);
    expect(Math.abs(width - right.x - right.width - left.x)).toBeLessThan(1);
    expect(left.y).toBe(right.y);
    const logo = (await top.locator('[data-slot="top-tab-center"] svg').boundingBox())!;
    expect(Math.abs(logo.x + logo.width / 2 - width / 2)).toBeLessThan(1);
    expect(Math.abs(logo.y + logo.height / 2 - left.y - left.height / 2)).toBeLessThan(1);
    const plusCenters = await page
      .getByRole("button", { name: /^(New thread|Create channel)$/ })
      .locator("svg")
      .evaluateAll((icons) =>
        icons.map((icon) => {
          const box = icon.getBoundingClientRect();
          return box.x + box.width / 2;
        }),
      );
    expect(plusCenters.length).toBeGreaterThan(1);
    expect(Math.max(...plusCenters) - Math.min(...plusCenters)).toBeLessThan(1);
    const pane = page.getByRole("tabpanel");
    expect(await pane.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    await page.screenshot({ path: info.outputPath("chats-" + width + ".png"), scale: "css" });
  }
  await page.setViewportSize({ width: 393, height: 852 });
  await page.getByText("design-crit", { exact: true }).tap();
  await expect(page.getByText("Safe-area insets look sharp on iPhone 17 Pro.").first()).toBeVisible(
    { timeout: 4000 },
  );
  await page.screenshot({ path: info.outputPath("channel.png"), scale: "css" });
  await page.getByRole("button", { name: "Back", exact: true }).tap();
  await page.getByRole("radio", { name: "Direct Messages" }).tap();
  await page.getByText("Eli", { exact: true }).first().tap();
  await expect(page.getByText("Check the layout")).toBeVisible({ timeout: 4000 });
  await page.screenshot({ path: info.outputPath("direct.png"), scale: "css" });
  await page.getByRole("button", { name: "Back", exact: true }).tap();
  await page.getByRole("radio", { name: "Channels" }).tap();
  await page.getByText("Studio audio", { exact: true }).tap();
  await expect(page.getByRole("button", { name: "Join", exact: true })).toBeVisible({
    timeout: 4000,
  });
  await page.screenshot({ path: info.outputPath("voice.png"), scale: "css" });
  expect(errors).toEqual([]);
});

test("New thread slides up and dismisses without losing keyboard clearance", async ({
  page,
}, info) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await bootMobileApp(page, { signedIn: true, work: true, chats: true });
  await page.getByRole("tab", { name: "Chats" }).tap();
  const trigger = page.getByRole("button", { name: "New thread", exact: true }).first();
  const sheet = page.getByRole("dialog", { name: "New thread" });
  await trigger.tap();
  await expect(sheet).toBeVisible();
  await sheet.evaluate(async (el) => {
    await Promise.all(el.getAnimations().map((a) => a.finished.catch(() => {})));
  });
  await expect(sheet).toHaveCSS("outline-style", "none");
  await expect(sheet.locator('[data-slot="dialog-header"]')).toHaveCSS(
    "border-bottom-width",
    "0px",
  );
  await expect(sheet.locator('[data-slot="dialog-footer"]')).toHaveCSS("border-top-width", "0px");
  const input = sheet.getByRole("textbox");
  await expect(input).toBeFocused();
  await page.screenshot({ path: info.outputPath("thread.png"), scale: "css" });
  for (const width of [320, 430, 393]) {
    await page.setViewportSize({ width, height: 852 });
    const layout = await sheet.evaluate((el) => {
      const [cancel, create] = Array.from(
        el.querySelectorAll('[data-slot="dialog-footer"] button'),
        (button) => button.getBoundingClientRect(),
      );
      return {
        overflow: el.scrollWidth - el.clientWidth,
        sameRow: cancel.top === create.top,
        clear: cancel.right <= create.left && create.right <= el.clientWidth,
      };
    });
    expect(layout).toEqual({ overflow: 0, sameRow: true, clear: true });
  }
  await input.fill("Release notes");
  await setDeviceInsets(page, { keyboardHeight: 336 });
  const create = sheet.getByRole("button", { name: "Create" });
  const bounds = (await create.boundingBox())!;
  expect(bounds.y + bounds.height).toBeLessThan(852 - 336);
  await setDeviceInsets(page, { keyboardHeight: 0 });
  await sheet.getByRole("button", { name: "Cancel" }).tap();
  await expect(sheet).toHaveAttribute("data-leaving", "");
  await expect(sheet).toHaveCount(0);
  await trigger.tap();
  await expect(input).toHaveValue("");
  const grab = sheet.locator('[data-slot="bottom-sheet-grab"]');
  await grab.click();
  const box = (await grab.boundingBox())!;
  await page.mouse.move(195, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(195, 835, { steps: 12 });
  await page.mouse.up();
  await expect(sheet).toHaveCount(0, { timeout: 3000 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await trigger.tap();
  await expect(sheet).toBeVisible();
  await page.touchscreen.tap(150, 220);
  await expect(sheet).toHaveCount(0);
});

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
    await expect(page.getByText("Safe-area insets look sharp on iPhone 17 Pro.")).toBeVisible();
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
    await expect(
      page.getByRole("button", { name: "Choose remote computer" }).first(),
    ).toBeVisible();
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
  test("Search uses desktop filters and opens channels, voice, messages and tasks", async ({
    page,
  }, info) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await bootMobileApp(page, { signedIn: true, work: true, chats: true, tasks: true });
    const search = page.getByRole("tab", { name: "Search" });
    await search.tap();
    const input = page.getByRole("combobox", { name: "Search" });
    await expect(input).toBeVisible({ timeout: 3500 });
    await expect(page.getByText("Jump to")).toBeVisible();
    await expect(input).toBeFocused();
    await expect(page.locator('[data-slot="tab-bar"]')).toBeHidden();
    await expect(page.locator('[data-slot="top-tab-bar"]')).toBeHidden();
    const agents = page.getByRole("button", { name: "Agents", exact: true });
    await agents.tap();
    await expect(input).toHaveValue("");
    await expect(input).toHaveAttribute("placeholder", "Search agents");
    await expect(page.getByRole("option").first()).toBeVisible({ timeout: 3500 });
    await page.screenshot({ path: info.outputPath("agents.png"), scale: "css" });
    await agents.tap();
    await expect(page.getByRole("button", { name: "Files", exact: true })).toHaveCount(0);
    const option = (name: string) => page.getByRole("option", { name, exact: true });
    for (const width of [320, 393, 430]) {
      await page.setViewportSize({ width, height: 852 });
      await input.fill("");
      const filters = page.getByRole("group", { name: "Search filters" });
      expect(await filters.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(
        1,
      );
      await page.screenshot({ path: info.outputPath("search-" + width + ".png"), scale: "css" });
      await input.fill("spacing");
      const task = option("UI-1 Check mobile spacing");
      await expect(task).toBeVisible({ timeout: 4000 });
      await expect(task.locator("mark").first()).toHaveText("spacing");
      await expect(page.getByText("Top hit")).toBeVisible();
      const pane = page.getByRole("dialog", { name: "Search" });
      expect(await pane.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
      await page.screenshot({ path: info.outputPath("results-" + width + ".png"), scale: "css" });
      await setDeviceInsets(page, { keyboardHeight: 336 });
      const list = (await page.getByRole("listbox").boundingBox())!;
      expect(list.y + list.height).toBeLessThanOrEqual(852 - 336);
      await setDeviceInsets(page, { keyboardHeight: 0 });
    }
    await option("UI-1 Check mobile spacing").tap();
    await expect(page.getByText("Verify the safe area").first()).toBeVisible({ timeout: 4000 });
    await page.getByRole("button", { name: "Close", exact: true }).last().tap();
    await search.tap();
    await input.fill("design-crit");
    await option("design-crit").tap();
    await expect(
      page.getByText("Safe-area insets look sharp on iPhone 17 Pro.").first(),
    ).toBeVisible({ timeout: 4000 });
    await search.tap();
    await input.fill("Studio audio");
    await option("Studio audio").tap();
    await expect(page.getByRole("button", { name: "Join", exact: true })).toBeVisible({
      timeout: 4000,
    });
    await search.tap();
    await input.fill("safe-area");
    await page.getByRole("button", { name: "Messages", exact: true }).tap();
    await expect(input).toHaveValue("safe-area");
    await option("Kai Chen").tap();
    await expect(
      page.getByText("Safe-area insets look sharp on iPhone 17 Pro.").first(),
    ).toBeVisible({ timeout: 4000 });
    expect(errors).toEqual([]);
  });

  test("ComputersScreen and ComputerDetailScreen", async ({ page }) => {
    await bootMobileApp(page, { signedIn: true, onlineComputer: true });

    await page.getByRole("tab", { name: "You" }).tap();
    await page.getByRole("button", { name: /^Devices( View)?$/ }).tap();
    await expect(page.getByRole("heading", { name: "Devices", exact: true })).toBeVisible();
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
    await page
      .getByRole("button", { name: /Back|You/i })
      .first()
      .click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();

    // Sub-page: Security (Two-factor & password)
    await page.getByRole("button", { name: /Two-factor & password/ }).click();
    await expect(page.getByRole("heading", { name: "Security" })).toBeVisible();
    await checkScreen(page, "you-security");
    await page
      .getByRole("button", { name: /Back|You/i })
      .first()
      .click();
    await expect(page.getByRole("heading", { name: "You" })).toBeVisible();

    // Sub-page: Devices & sessions
    await page.getByRole("button", { name: /Devices & sessions/ }).click();
    await expect(page.getByRole("heading", { name: "Devices & sessions" })).toBeVisible();
    await checkScreen(page, "you-sessions");
    await page
      .getByRole("button", { name: /Back|You/i })
      .first()
      .click();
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
test("Search sheet supports long Space names, clearing and drag dismissal", async ({
  page,
}, info) => {
  await installMockMobileHost(page, { signedIn: true, work: true, chats: true });
  await page.route("**/spaces*", async (route) => {
    if (!new URL(route.request().url()).pathname.endsWith("/spaces")) return route.fallback();
    return route.fulfill({
      json: {
        spaces: [{ ...MOCK_SPACES[0], name: "Misty Studio Mobile Product and Engineering Team" }],
        invitations: [],
        join_requests: [],
      },
    });
  });
  await page.goto("/");
  await setDeviceInsets(page, { insetTop: 59, insetBottom: 34 });
  await page.setViewportSize({ width: 320, height: 852 });
  await page.getByRole("tab", { name: "Search" }).tap();
  const sheet = page.getByRole("dialog", { name: "Search" });
  const input = sheet.getByRole("combobox");
  await input.fill("@");
  const result = sheet.getByRole("option").first();
  await expect(result).toBeVisible({ timeout: 4000 });
  await expect(result).toContainText("Misty Studio Mobile");
  await expect(input).toHaveValue("");
  expect(await result.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await page.screenshot({ path: info.outputPath("agent-narrow.png"), scale: "css" });
  await input.fill("Builder");
  await sheet.getByRole("button", { name: "Clear search" }).tap();
  await expect(input).toHaveValue("");
  await expect(input).toBeFocused();
  await input.press("Backspace");
  await expect(sheet.getByText("Jump to")).toBeVisible();
  const grip = await sheet.locator('[data-slot="bottom-sheet-grab"]').boundingBox();
  await page.mouse.move(160, grip!.y + 10);
  await page.mouse.down();
  await page.mouse.move(160, 740, { steps: 14 });
  await page.mouse.up();
  await expect(sheet).toHaveCount(0, { timeout: 2500 });
  await expect(page.getByRole("tab", { name: "Work" })).toHaveAttribute("aria-selected", "true");
});
