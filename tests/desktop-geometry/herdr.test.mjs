import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium, webkit } from "@playwright/test";
import { buildHerdrFixture } from "./herdr_build.mjs";
import { checkTitleTools } from "./check_title_tools.mjs";

const { css, script } = await buildHerdrFixture();

async function measure(page, width, height) {
  await page.setViewportSize({ width, height });
  await page.waitForSelector(".terminal-host[data-rows]");
  // xterm updates its renderer on a later frame than FitAddon's row count.
  await page.waitForFunction(() => {
    const host = globalThis.document.querySelector(".terminal-host");
    const screen = host.querySelector(".xterm-screen");
    return ["width", "height"].every((axis) => {
      const count = Number(axis === "width" ? host.dataset.cols : host.dataset.rows);
      const used = screen.getBoundingClientRect()[axis];
      const spare = host.getBoundingClientRect()[axis] - used;
      return spare >= -1 && spare < used / count + 1;
    });
  });
  const bounds = await page.evaluate(() => {
    const element = (selector) => globalThis.document.querySelector(selector);
    const box = (selector) => element(selector).getBoundingClientRect().toJSON();
    const host = element(".terminal-host");
    const title = element('[data-slot="terminal-title-slot"]');
    const hitArea = (button) => {
      const { left, right, width, top, height } = button.getBoundingClientRect();
      return {
        name: button.getAttribute("aria-label"),
        x: left,
        width,
        height,
        reachable: [left + 1, right - 1].every((x) =>
          button.contains(globalThis.document.elementFromPoint(x, top + height / 2)),
        ),
      };
    };
    const count = element("[data-presence-count]");
    const tabs = element('[role="tablist"]').parentElement.getBoundingClientRect();
    const selected = element('[role="tab"][aria-selected="true"]');
    const active = selected.getBoundingClientRect();
    const left = Math.max(tabs.left, active.left);
    const right = Math.min(tabs.right, active.right);
    const controls = globalThis.document.querySelectorAll(
      ".misty-sidebar-head button, [data-tab-tools] > button, [data-workspace-presence]",
    );
    return {
      actions: Array.from(title.querySelectorAll("button"), hitArea),
      chrome: Array.from(controls, hitArea),
      visibleTab: right - left,
      activeReachable: selected.contains(
        globalThis.document.elementFromPoint((left + right) / 2, (active.top + active.bottom) / 2),
      ),
      clearsLights: !!element(".misty-sidebar-head[data-clears-lights]"),
      lightsInset: box(".misty-sidebar-head button").left - box(".misty-sidebar-head").left,
      history: box(".misty-sidebar-head"),
      strip: box("[data-window-tab-strip]"),
      presence: count && (count.offsetWidth ? count.textContent : "avatars"),
      launches: globalThis.document.body.dataset.launches,
      titleInTabs: !!title.closest('[data-window-toolbar="beside-drawer"]'),
      duplicateBars: globalThis.document.querySelectorAll('[data-slot="terminal-workspace-bar"]')
        .length,
      pane: box('[role="tabpanel"]'),
      client: box("[data-misty-herdr]"),
      stage: box("[data-herdr-stage]"),
      seam: parseFloat(globalThis.getComputedStyle(element('[role="tabpanel"]')).paddingTop),
      toolbar: box('[data-window-toolbar="beside-drawer"]'),
      host: box(".terminal-host"),
      screen: box(".xterm-screen"),
      cols: Number(host.dataset.cols),
      rows: Number(host.dataset.rows),
      overflow: globalThis.document.documentElement.scrollWidth - globalThis.window.innerWidth,
    };
  });
  const info = JSON.stringify({ width, height, bounds });
  assert.equal(bounds.launches, "1", info);
  assert.ok(bounds.titleInTabs, info);
  assert.equal(bounds.duplicateBars, 0, info);
  assert.equal(bounds.overflow, 0, info);
  const { pane, client, host, screen, toolbar, cols, rows } = bounds;
  assert.ok(Math.abs(pane.top - toolbar.bottom) < 1, info);
  assert.ok(Math.abs(client.top - pane.top - bounds.seam) < 1, info);
  for (const edge of ["top", "left", "bottom", "right"]) {
    const direction = edge === "top" || edge === "left" ? 1 : -1;
    const gap = edge === "bottom" && height <= 240 ? 0 : 6;
    assert.ok(Math.abs((host[edge] - client[edge]) * direction - gap) < 0.1, info);
    assert.ok(Math.abs(host[edge] - bounds.stage[edge]) < 0.1, info);
  }
  assert.ok(Math.abs(screen.top - host.top) < 0.1 && Math.abs(screen.left - host.left) < 0.1, info);
  assert.ok(cols > 20 && rows >= (height >= 420 ? 10 : 4), info);
  // The frame gutter lives outside the measured host. A fractional cell is
  // the only space that may be left unused inside the fitted grid.
  for (const [axis, count] of [
    ["width", cols],
    ["height", rows],
  ]) {
    const spare = host[axis] - screen[axis];
    assert.ok(spare >= -1 && spare < screen[axis] / count + 1, info);
  }
  assert.deepEqual(
    bounds.actions.map((button) => button.name),
    ["Switch to Shells", "Continue in Workbench", "Herdr sessions"],
    info,
  );
  assert.ok(bounds.visibleTab >= (width >= 640 ? 70 : width >= 465 ? 60 : 30), info);
  assert.ok(bounds.activeReachable, info);
  if (bounds.clearsLights)
    assert.ok(Math.abs(bounds.lightsInset - (width <= 544 ? width * 0.16 : 100)) < 0.1, info);
  if (width <= 384 && bounds.clearsLights) {
    assert.ok(bounds.strip.top >= bounds.history.bottom - 1, info);
  } else {
    assert.ok(Math.abs(bounds.strip.top - bounds.history.top) < 1, info);
  }
  if (bounds.presence) assert.equal(bounds.presence, width <= 768 ? "12" : "avatars", info);
  for (const button of [...bounds.actions, ...bounds.chrome])
    assert.ok(button.reachable && button.width >= 24 && button.height >= 24, info);
  await checkTitleTools(page, { terminal: true });
}

async function checkPickers(page, presence) {
  const space = page
    .locator("[data-slot=app-rail]")
    .getByRole("button", { name: /^Switch Space,/ });
  assert.equal(await page.getByRole("button", { name: /^Switch Space,/ }).count(), 1);
  assert.equal(
    await page
      .locator("[data-window-toolbar]")
      .getByRole("button", { name: /^Switch Space,/ })
      .count(),
    0,
  );
  await space.press("Enter");
  await page.getByRole("dialog", { name: "Switch Space" }).waitFor();
  await page.keyboard.press("Escape");
  if (!presence) return;
  await page.getByRole("button", { name: "12 here" }).click();
  const people = page.getByRole("dialog", { name: "People here" });
  await people.waitFor();
  const entries = people.getByRole("button");
  assert.equal(await entries.count(), 12);
  // Radix measures the first render off-screen before positioning the portal.
  await people.evaluate(
    () =>
      new Promise((done) =>
        globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(done)),
      ),
  );
  await entries.last().scrollIntoViewIfNeeded();
  const box = await people.boundingBox();
  const viewport = page.viewportSize();
  assert.ok(box.x >= 0 && box.x + box.width <= viewport.width + 1);
  assert.ok(box.y >= 0 && box.y + box.height <= viewport.height + 1);
  await entries.last().press("Enter");
  assert.equal(await page.locator("body").getAttribute("data-route"), "/spaces/fixture/tasks");
  await page.keyboard.press("Escape");
}

async function checkCompactRail(page) {
  const rail = page.locator("[data-slot=app-rail]");
  const buttons = rail.getByRole("button");
  const names = [
    "Switch mode",
    "Switch Space",
    "More",
    "Settings",
    "Return to call",
    "Camera",
    "Share",
    "React",
    "Leave",
    "Deafen",
    "Mute",
    "Account",
  ];
  const labels = await buttons.evaluateAll((nodes) =>
    nodes.map((node) => node.getAttribute("aria-label")?.split(",")[0]),
  );
  assert.deepEqual(labels, names);
  const call = rail.locator("[data-slot=rail-call-controls]");
  const scroll = (element) => element.evaluate((node) => node.scrollTop);
  for (const area of [rail, call])
    assert.match(
      await area.evaluate((node) => globalThis.getComputedStyle(node).overflowY),
      /^(auto|scroll)$/,
    );
  const first = buttons.first();
  await first.focus();
  // Check the browser's own keyboard scrolling before Playwright can scroll
  // the target into view on click. The outer rail and call both overflow.
  for (let i = 0; i < names.length; i++) {
    if (i > 0) await page.keyboard.press("ArrowDown");
    const button = buttons.nth(i);
    const state = await button.evaluate(async (node) => {
      await new Promise((done) =>
        globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(done)),
      );
      const { left, top, width, height } = node.getBoundingClientRect();
      return {
        focused: node === globalThis.document.activeElement,
        hit: node.contains(
          globalThis.document.elementFromPoint(left + width / 2, top + height / 2),
        ),
        width,
        height,
      };
    });
    const detail = JSON.stringify({ name: names[i], state });
    assert.ok(state.focused && state.hit && state.width >= 24 && state.height >= 24, detail);
    if (names[i] === "Leave") assert.ok((await scroll(call)) > 0, detail);
  }
  assert.ok((await scroll(rail)) > 0);
  // Exercise a pointer return from the foot of the rail, including the
  // nested call scroller and the destination folded into More.
  for (let i = names.length - 1; i >= 3; i--) {
    await buttons.nth(i).click();
    assert.equal(await page.locator("body").getAttribute("data-rail-action"), names[i]);
  }
  await rail.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Home" }).waitFor();
  await page.keyboard.press("Escape");
  await first.click();
  const menu = page.getByRole("menu", { name: "Switch mode" });
  await menu.waitFor();
  await page.keyboard.press("Escape");
  // Radix restores accessibility of the underlying rail on unmount.
  await menu.waitFor({ state: "detached" });
  assert.equal(await page.evaluate(() => globalThis.window.scrollY), 0);
}

for (const engine of [webkit, chromium]) {
  test(engine.name() + " primary Herdr workspace", async (t) => {
    const browser = await engine.launch();
    try {
      for (const { right, presence } of [
        { right: false, presence: false },
        { right: false, presence: true },
        { right: true, presence: true },
      ]) {
        await t.test(
          (right ? "right" : "left") + (presence ? " with members" : " alone"),
          async () => {
            const page = await browser.newPage({
              viewport: { width: 1120, height: 640 },
              reducedMotion: "reduce",
            });
            const errors = [];
            page.setDefaultTimeout(3500);
            page.on("pageerror", (error) => errors.push(error.message));
            await page.route("**/*", (route) => route.abort());
            await page.setContent(
              '<!doctype html><div id="root" ' +
                (right ? "data-right " : "") +
                (presence ? "data-presence" : "") +
                "></div>",
            );
            await page.addStyleTag({ content: css });
            await page.addScriptTag({ content: script });
            for (const theme of ["light", "dark"]) {
              await page.evaluate(
                (name) => (globalThis.document.documentElement.dataset.theme = name),
                theme,
              );
              await measure(page, 1120, 640);
              await measure(page, 640, 420);
              await measure(page, 480, 315);
              await measure(page, 400, 263);
              await measure(page, 385, 253);
              await measure(page, 384, 252);
              await measure(page, 320, 210);
              if (presence) await checkCompactRail(page);
              await checkPickers(page, presence);
            }
            const menu = page.getByRole("button", { name: "Herdr sessions" });
            await menu.focus();
            await menu.press("Enter");
            await page.getByRole("menuitem", { name: "Choose computer" }).click();
            assert.equal(await page.locator("body").getAttribute("data-action"), "computer");
            await menu.click();
            await page.getByRole("menuitem", { name: "Detach Herdr" }).click();
            const attach = page.getByRole("button", { name: "Reattach" });
            await attach.waitFor();
            assert.equal(await page.locator(".terminal-host").count(), 0);
            await attach.click();
            await measure(page, 960, 560);
            assert.equal(await page.locator(".xterm").count(), 1);
            await page.getByRole("button", { name: "Continue in Workbench" }).click();
            assert.equal(await page.locator("body").getAttribute("data-action"), "workbench");
            assert.deepEqual(errors, []);
            await page.close();
          },
        );
      }
    } finally {
      await browser.close();
    }
  });
}
