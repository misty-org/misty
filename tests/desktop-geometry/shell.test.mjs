// Use the real UI stylesheet and components without opening a desktop window or touching any user data.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { checkEditorDensity } from "./check_editor_density.mjs";
import { checkDensity } from "./check_density.mjs";
import { checkModeMenu } from "./check_mode_menu.mjs";
import { checkTitleTools } from "./check_title_tools.mjs";
import { checkControlHover } from "./check_control_hover.mjs";
import { checkSidebar } from "./check_sidebar.mjs";
import { checkBotRows, checkBotTools, checkHoverHints } from "./check_bot_rows.mjs";
import { chromium, webkit } from "@playwright/test";

const buildResult = await build({
  configFile: false,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  logLevel: "error",
  plugins: [react(), tailwindcss()],
  resolve: {
    dedupe: ["react", "react-dom"],
    alias: [
      {
        find: /^@\/(?:features\/app-windows|shared\/lib\/device_setting|shared\/platform\/tauri|native\/runtime)$/,
        replacement: fileURLToPath(new URL("./offline_shell.ts", import.meta.url)),
      },
      { find: "@", replacement: fileURLToPath(new URL("../../src", import.meta.url)) },
    ],
  },
  build: {
    write: false,
    minify: false,
    lib: {
      entry: fileURLToPath(new URL("./shell.tsx", import.meta.url)),
      name: "MistyTest",
      formats: ["iife"],
    },
  },
});
const { output } = Array.isArray(buildResult) ? buildResult[0] : buildResult;
const css = output.find((file) => file.fileName.endsWith(".css")).source;
const script = output.find((file) => file.type === "chunk").code;

for (const engine of [webkit, chromium]) {
  test(engine.name() + " desktop shell", async (t) => {
    const browser = await engine.launch();
    try {
      const page = await browser.newPage({ reducedMotion: "reduce" });
      const errors = [];
      page.on("pageerror", (error) => errors.push(error.message));
      page.setDefaultTimeout(3000);
      await page.setContent('<div id="root"></div>');
      await page.addStyleTag({ content: css });
      await page.addScriptTag({ content: script });
      const search = page.getByRole("button", { name: "Search", exact: true });
      await search.waitFor();
      await t.test("Desktop and touch controls retain their density and glyph slots", () =>
        checkDensity(browser, css, script),
      );
      await t.test("Desktop controls and Workbench tools stay still on hover", () =>
        checkControlHover(browser, css, script),
      );
      await t.test("Editor glyphs scale with desktop controls while artwork retains its size", () =>
        checkEditorDensity(browser, css),
      );
      await t.test("Mode menu clears its highlight and tooltip after closing", () =>
        checkModeMenu(browser, css, script),
      );
      await t.test("Title controls and New tab match the tab face with a smaller close action", async () => {
        await page.setViewportSize({ width: 1240, height: 680 });
        await checkTitleTools(page);
      });
      await t.test("Only the four navigation controls separate native chrome and tabs", async () => {
        for (const width of [480, 640, 1120, 1440]) {
          await page.setViewportSize({ width, height: 600 });
          for (const autoHide of [false, true]) {
            const bounds = await page.evaluate(async (hidden) => {
              document.body.dataset.selected = "";
              document.documentElement.dataset.theme = hidden ? "light" : "dark";
              document
                .querySelector('[data-slot="app-workspace-shell"]')
                .toggleAttribute("data-rail-auto-hide", hidden);
              document
                .querySelector(".misty-sidebar-drawer")
                .toggleAttribute("data-app-rail-auto-hide", hidden);
              // Let the viewport and rail styles settle before reading the tab anchor.
              await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
              const head = document.querySelector(".misty-sidebar-head");
              await Promise.all(head.getAnimations().map((animation) => animation.finished));
              const controls = Array.from(head.querySelectorAll("button"), (button) => {
                const { left, right, width, top, height } = button.getBoundingClientRect();
                return {
                  left,
                  right,
                  width,
                  label: button.getAttribute("aria-label"),
                  radius: getComputedStyle(button).borderRadius,
                  visible: [left + 1, right - 1].every((x) =>
                    button.contains(document.elementFromPoint(x, top + height / 2)),
                  ),
                };
              });
              return {
                controls,
                newTabRadius: getComputedStyle(
                  document.querySelector('[data-window-toolbar] button[aria-label="New tab"]'),
                ).borderRadius,
                firstTab: head.nextElementSibling.querySelector('[role="tablist"]').getBoundingClientRect().left,
              };
            }, autoHide);
            const context = JSON.stringify({ width, autoHide, bounds });
            assert.deepEqual(bounds.controls.map((button) => button.label),
              ["Hide the sidebar", "Back", "Forward", "Search"], context);
            assert.equal(bounds.newTabRadius, "6px", context);
            const leftGap = bounds.controls[0].left - 100;
            const rightGap = bounds.firstTab - bounds.controls.at(-1).right - 6;
            assert.ok(leftGap >= 0 && Math.abs(leftGap - rightGap) < 0.1, context);
            for (const [i, control] of bounds.controls.entries()) {
              assert.equal(control.radius, bounds.newTabRadius, context);
              assert.ok(control.visible && control.width >= 24, context);
              if (i) assert.ok(control.left >= bounds.controls[i - 1].right, context);
            }
            // The first tab follows the minimum workbench drawer, even when
            // navigation keeps a fixed gap between the four controls.
            const drawer = Math.min(256, Math.max(200, width - 320));
            const navigation = 100 + bounds.controls.length * (30 + 6);
            const anchor = Math.max(navigation, drawer + (autoHide ? 0 : 52));
            assert.ok(Math.abs(bounds.firstTab - anchor) < 0.2, context);
            await search.click();
            assert.equal(await page.locator("body").getAttribute("data-selected"), "Search");
          }
        }
      });
      await t.test(
        "window controls and tab icons share a centerline with even gaps above and below the tabs",
        async () => {
          await page.setViewportSize({ width: 1240, height: 680 });
          for (const mode of ["workbench", "terminal", "humans"]) {
            const layout = await page.evaluate((mode) => {
              const shell = document.querySelector('[data-slot="app-workspace-shell"]');
              shell.dataset.shellMode = mode;
              shell
                .querySelector(".misty-sidebar-drawer")
                .removeAttribute("data-app-rail-auto-hide");
              const bar = shell.querySelector("[data-window-toolbar]");
              const active = bar.querySelector("[data-selected]").getBoundingClientRect();
              const frames = Array.from(
                shell.querySelectorAll("[data-page-start]"),
                (node) => node.getBoundingClientRect().top,
              );
              const centers = Array.from(bar.querySelectorAll("svg"), (icon) => {
                const { y, height } = icon.getBoundingClientRect();
                return y + height / 2;
              });
              const sidebar = shell.querySelector('[data-slot="pane-frame"]');
              const mask = getComputedStyle(sidebar, "::after");
              const buttons = Array.from(
                bar.querySelectorAll(".misty-sidebar-head [data-icon-button]"),
                (el) => el.getBoundingClientRect(),
              );
              return {
                mode,
                centers,
                frames,
                top: active.top - bar.getBoundingClientRect().top,
                bottom: frames[0] - active.bottom,
                radius: mask.borderTopLeftRadius,
                join: mask.borderTopRightRadius,
                gaps: buttons.slice(1).map((button, i) => button.left - buttons[i].right),
                tabGap: parseFloat(
                  getComputedStyle(bar.querySelector('[role="tablist"]')).columnGap,
                ),
              };
            }, mode);
            const context = JSON.stringify(layout);
            assert.ok(layout.centers.length >= 9, context);
            assert.ok(Math.max(...layout.centers) - Math.min(...layout.centers) <= 1, context);
            assert.ok(
              layout.gaps.length === 3 &&
                layout.gaps.every((gap) => Math.abs(gap - 6) < 0.1) &&
                Math.abs(layout.tabGap - 4.4) < 0.1,
              context,
            );
            assert.ok(layout.top > 4 && Math.abs(layout.top - layout.bottom) <= 1, context);
            assert.equal(layout.frames[0], layout.frames[1], context);
            assert.ok(parseFloat(layout.radius) >= 12 && parseFloat(layout.join) === 0, context);
          }
        },
      );
      await t.test("window tabs keep equal widths and stationary close buttons", async () => {
        await page.setViewportSize({ width: 1240, height: 680 });
        const tabs = page.locator('[data-window-toolbar] [role="tab"]');
        const measure = () => tabs.evaluateAll((items) => items.map((tab) => {
          const box = tab.closest("[data-reorder-preview]");
          const close = box.querySelector("[data-reorder-ignore]");
          const label = tab.lastElementChild;
          const rect = box.getBoundingClientRect();
          return {
            left: rect.left, width: rect.width, close: close.getBoundingClientRect().left,
            clipped: label.scrollWidth > label.clientWidth + 1,
            radius: getComputedStyle(box).borderRadius,
          };
        }));
        await page.locator(".misty-sidebar-head").first().evaluate(async (head) => {
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          await Promise.all(head.getAnimations().map((animation) => animation.finished));
        });
        const initial = await measure();
        assert.equal(initial.length, 3);
        for (const [i, tab] of initial.entries()) {
          assert.ok(Math.abs(tab.width - 167.2) < 0.1 && !tab.clipped, JSON.stringify(tab));
          assert.ok(tab.close > tab.left && tab.close < tab.left + tab.width);
          assert.equal(tab.radius, "6px");
          await tabs.nth(i).hover();
          assert.deepEqual(await measure(), initial);
        }
        await page.setViewportSize({ width: 480, height: 680 });
        const crowded = await measure();
        assert.ok(crowded[0].width < initial[0].width && crowded[0].width >= 100);
        assert.ok(crowded.every((item) => item.width > 0));
      });
      await t.test("a narrow Terminal chat keeps the transcript visible", async () => {
        const [header, body] = await page
          .locator('[data-slot="terminal-chat"] > div')
          .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect().height));
        assert.ok(header <= 180 && body >= 180, JSON.stringify({ header, body }));
      });
      await t.test(
        "mute and deafen stay on the rail with keyboard and pointer access to devices",
        async () => {
          await page.evaluate(() => {
            // Isolate the audio fixture from the separate title bar and narrow transcript.
            for (const element of document.querySelectorAll("#root > :not([data-audio])"))
              element.hidden = true;
          });
          for (const width of [320, 760]) {
            await page.setViewportSize({ width, height: 360 });
            for (const active of [false, true]) {
              for (const side of ["left", "right"]) {
                await page.evaluate(
                  ({ side, active }) => {
                    document.documentElement.dataset.theme =
                      window.innerWidth === 320 ? "dark" : "light";
                    for (const el of document.querySelectorAll("[data-audio]"))
                      el.hidden = el.dataset.audio !== side + "-" + active;
                  },
                  { side, active },
                );
                const mute = page.getByRole("button", { name: "Mute", exact: true });
                const deafen = page.getByRole("button", { name: "Deafen", exact: true });
                const mic = await mute.boundingBox(),
                  speakers = await deafen.boundingBox();
                assert.ok(mic.y + mic.height <= speakers.y && mic.x === speakers.x);
                assert.ok(
                  side === "left"
                    ? mic.x >= 0 && mic.x + mic.width <= 52
                    : mic.x >= width - 52 && mic.x + mic.width <= width,
                  JSON.stringify({ width, side, active, mic, speakers }),
                );
                for (const control of [mute, deafen]) {
                  await control.click();
                  assert.equal(
                    await page.locator("body").getAttribute("data-selected"),
                    await control.getAttribute("aria-label"),
                  );
                }
                assert.equal(await page.getByRole("dialog").count(), 0);
                await mute.click({ button: "right" });
                await page.getByRole("menuitem", { name: "Default input" }).click();
                assert.equal(await page.locator("body").getAttribute("data-selected"), "input");
                await deafen.press("Shift+F10");
                await page.getByRole("menuitem", { name: "Default speakers" }).click();
                assert.equal(await page.locator("body").getAttribute("data-selected"), "output");
                await page.getByRole("menu").waitFor({ state: "hidden" });
                if (active) {
                  await page.getByRole("button", { name: /Return to call/ }).click();
                  assert.equal(await page.locator("body").getAttribute("data-selected"), "Call");
                }
              }
            }
          }
        },
      );
      await t.test(
        "status badges scale with the face and leave the account and mic targets intact",
        async () => {
          await page.setViewportSize({ width: 630, height: 480 });
          await page.evaluate(() => {
            for (const el of document.querySelectorAll("#root > *"))
              el.hidden = !el.hasAttribute("data-profile-check");
          });
          for (const mode of ["workbench", "terminal", "humans"]) {
            const geometry = await page.evaluate((mode) => {
              const root = document.querySelector("[data-profile-check]");
              root.querySelector("[data-shell-mode]").dataset.shellMode = mode;
              const rect = (e) => e.getBoundingClientRect().toJSON();
              const account = root.querySelector("button[aria-label=Account]");
              const mic = root.querySelector("button[aria-label=Microphone]");
              const hit = (button) => {
                const { left, right, top, bottom, width, height } = rect(button);
                const x = left + width / 2;
                const y = top + height / 2;
                return [[left + 1, y], [right - 1, y], [x, top + 1], [x, bottom - 1]].every(
                  ([x, y]) => button.contains(document.elementFromPoint(x, y)),
                );
              };
              const badges = Array.from(
                root.querySelectorAll("[data-slot=presence-face]"),
                (el) => {
                  const badge = el.querySelector("[data-slot=presence-badge]");
                  return {
                    face: rect(el.querySelector("[data-slot=avatar]")),
                    badge: rect(badge),
                    glyph: rect(badge.querySelector("svg")),
                    cutout: getComputedStyle(el.firstElementChild).maskImage,
                  };
                },
              );
              return {
                badges,
                lane: rect(root.querySelector("[data-rail-account]")),
                account: rect(account),
                mic: rect(mic),
                reachable: hit(account) && hit(mic),
                icon: rect(mic.querySelector("svg")),
              };
            }, mode);
            const { badges, account, mic, icon } = geometry;
            assert.equal(badges.length, 7);
            for (const { face, badge, glyph } of badges) {
              const detail = JSON.stringify({ mode, face, badge, glyph });
              assert.ok(
                glyph.width >= face.width * 0.24 && glyph.width <= face.width * 0.31,
                detail,
              );
              assert.ok(
                Math.abs(glyph.width - badge.width) < 0.1 &&
                  Math.abs(glyph.height - badge.height) < 0.1,
                detail,
              );
              assert.ok(
                glyph.right <= face.right + 0.1 && glyph.bottom <= face.bottom + 0.1,
                detail,
              );
              assert.ok(
                glyph.left >= face.left + face.width * 0.65 &&
                  glyph.top >= face.top + face.height * 0.65,
                detail,
              );
            }
            const rail = badges[0];
            assert.match(rail.cutout, /radial-gradient/);
            assert.ok(Math.abs(icon.width - 16) < 0.1);
            assert.ok(Math.abs(icon.height - 16) < 0.1);
            const detail = JSON.stringify({ mode, rail, account, mic, lane: geometry.lane });
            assert.ok(account.width >= 32 && account.height >= 32 && geometry.reachable, detail);
            assert.ok(mic.width === 30 && mic.height === 30, detail);
            assert.ok(geometry.lane.right - rail.glyph.right >= 8, detail);
            const center = (box) => (box.left + box.right) / 2;
            for (const box of [rail.face, account, mic, icon])
              assert.ok(Math.abs(center(box) - center(geometry.lane)) < 0.25, detail);
            assert.ok(account.top - mic.bottom >= 6, detail);
            const profile = page.getByRole("button", { name: "Account", exact: true });
            await profile.click({
              position: {
                x: rail.glyph.x - account.x + rail.glyph.width / 2,
                y: rail.glyph.y - account.y + rail.glyph.height / 2,
              },
            });
            assert.equal(await page.locator("body").getAttribute("data-selected"), "account");
          }
        },
      );
      await t.test(
        "Repository actions fit narrow columns and remain reachable via More",
        async () => {
          await page.evaluate(() => {
            for (const element of document.querySelectorAll("#root > *"))
              element.hidden = !element.hasAttribute("data-review");
          });
          await page.setViewportSize({ width: 800, height: 580 });
          const review = page.locator("[data-review]");
          for (const width of [185, 240, 340, 500]) {
            await review.evaluate(async (el, width) => {
              el.style.width = width + "px";
              await new Promise((resolve) =>
                requestAnimationFrame(() => requestAnimationFrame(resolve)),
              );
            }, width);
            const misses = await review.evaluate((el) => {
              const edge = el.getBoundingClientRect();
              return Array.from(el.querySelectorAll("button,input"))
                .filter((control) => {
                  if (control.closest('[aria-hidden="true"]') || !control.offsetWidth) return false;
                  const box = control.getBoundingClientRect();
                  const target = document.elementFromPoint(
                    box.x + box.width / 2,
                    box.y + box.height / 2,
                  );
                  return (
                    box.left < edge.left || box.right > edge.right || !control.contains(target)
                  );
                })
                .map((control) => control.getAttribute("aria-label") ?? control.textContent);
            });
            assert.deepEqual(misses, [], JSON.stringify({ width, misses }));
            await review.getByRole("button", { name: "Commit history" }).click();
            assert.equal(await page.locator("body").getAttribute("data-selected"), "history");
            const more = review.getByRole("button", { name: "More", exact: true });
            if (width === 185) assert.ok(await more.isVisible());
            const web = review.getByRole("button", { name: "Open repository in browser" });
            if (await web.isVisible()) await web.click();
            else {
              await more.click();
              await page.getByRole("menuitem", { name: "Open repository in browser" }).click();
              await page.getByRole("menu").waitFor({ state: "hidden" });
            }
            assert.equal(await page.locator("body").getAttribute("data-selected"), "web");
          }
        },
      );
      await t.test("Profile and session bot icons and labels stay aligned", () =>
        checkBotRows(page),
      );
      await t.test("Sidebar hints wait on each target and disappear on exit", () =>
        checkHoverHints(page),
      );
      await t.test("Channel actions share the active row surface", () => checkBotTools(page));
      await t.test("One fixed frame surrounds the sliding sidebar, Hub and chat", () =>
        checkSidebar(page),
      );
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  });
}
