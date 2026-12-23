// Use the real UI stylesheet and components without opening a desktop window or touching any user data.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { chromium, webkit } from "@playwright/test";

const buildResult = await build({
  configFile: false,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  logLevel: "error",
  plugins: [react(), tailwindcss()],
  resolve: {
    dedupe: ["react", "react-dom"],
  },
  build: {
    write: false,
    minify: false,
    lib: {
      entry: fileURLToPath(new URL("./review.tsx", import.meta.url)),
      name: "MistyTest",
      formats: ["iife"],
    },
  },
});
const { output } = Array.isArray(buildResult) ? buildResult[0] : buildResult;
const css = output.find((file) => file.fileName.endsWith(".css")).source;
const script = output.find((file) => file.type === "chunk").code;

for (const engine of [webkit, chromium]) {
  test(engine.name() + " pull request files", async (t) => {
    const browser = await engine.launch();
    try {
      await t.test("compact tabs fit their names and keep the open tab in view", async () => {
        const page = await browser.newPage({
          reducedMotion: "reduce",
          viewport: { width: 620, height: 200 },
        });
        page.setDefaultTimeout(4000);
        const errors = [];
        page.on("pageerror", (e) => errors.push(e.message));
        await page.route("**/*", (route) => route.abort());
        await page.setContent('<div id="root" data-tabs></div>');
        await page.addStyleTag({ content: css });
        await page.addScriptTag({ content: script });
        const strip = (label) => page.getByRole("tablist", { name: label, exact: true });
        await strip("Few").waitFor();
        const few = await strip("Few")
          .locator('[data-slot="strip-tab"]')
          .evaluateAll((tabs) =>
            tabs.map((tab) => {
              const name = tab.querySelector('[role="tab"]').lastElementChild;
              return {
                width: tab.getBoundingClientRect().width,
                max: parseFloat(getComputedStyle(tab).maxWidth),
                name: name.clientWidth,
                cut: name.scrollWidth > name.clientWidth + 1,
                icon: tab.querySelector('[role="tab"] svg').getBoundingClientRect().width,
                close: tab.querySelector("[data-tab-close]").getBoundingClientRect().width,
              };
            }),
          );
        const seen = JSON.stringify(few);
        assert.equal(few.length, 3);
        for (const tab of few) assert.ok(tab.name > 0 && tab.icon > 0 && tab.close > 0, seen);
        assert.deepEqual(
          few.map((tab) => tab.cut),
          [false, false, true],
          seen,
        );
        assert.ok(few[0].width < few[1].width && few[1].width < few[2].width, seen);
        assert.ok(Math.abs(few[2].width - few[2].max) <= 1, seen);

        // The Search tabs button shows once the row overflows, and must not cover the open tab.
        await page.getByRole("button", { name: "Search tabs" }).waitFor();
        const inView = () =>
          strip("Many").evaluate((list) => {
            const row = list.parentElement.getBoundingClientRect();
            const tab = list.querySelector("[data-selected]").getBoundingClientRect();
            return tab.width > 0 && tab.left >= row.left - 1 && tab.right <= row.right + 1;
          });
        const settle = () =>
          page.evaluate(
            () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
          );
        await settle();
        assert.ok(await inView(), "the last tab is cut off");
        const gap = await strip("Many").evaluate((list) => {
          const last = [...list.querySelectorAll('[data-slot="strip-tab"]')].at(-1);
          const add = document.querySelector('[aria-label="Add to Many"]');
          return add.getBoundingClientRect().left - last.getBoundingClientRect().right;
        });
        assert.ok(gap >= 0, "the button after the tabs covers them by " + -gap);
        await strip("Many").locator('[role="tab"][aria-selected="true"]').press("Home");
        for (let index = 1; index < 7; index += 1) {
          await settle();
          await strip("Many").locator('[role="tab"][aria-selected="true"]').press("ArrowRight");
          await settle();
          assert.ok(await inView(), "tab " + index + " is cut off");
        }
        assert.deepEqual(errors, []);
        await page.close();
      });
      for (const width of [330, 620, 1100]) {
        await t.test("inspect usage chart and price editor at " + width, async () => {
          const page = await browser.newPage({
            reducedMotion: "reduce",
            viewport: { width, height: 690 },
          });
          page.setDefaultTimeout(4000);
          const errors = [];
          page.on("pageerror", (e) => errors.push(e.message));
          await page.route("**/*", (route) => route.abort());
          await page.setContent('<div id="root" data-usage></div>');
          await page.addStyleTag({ content: css });
          await page.addScriptTag({ content: script });
          const chart = page.getByRole("slider");
          await chart.press("Home");
          assert.equal(await chart.getAttribute("aria-valuenow"), "1");
          await chart.press("ArrowRight");
          assert.equal(await chart.getAttribute("aria-valuenow"), "2");
          await page.getByRole("button", { name: /long-name-of-provider/ }).click();
          await page.getByRole("textbox", { name: "Output" }).fill("3");
          const bounds = await page
            .locator('[data-slot="dialog-body"]')
            .evaluate((node) => [node.clientWidth, node.scrollWidth]);
          assert.ok(bounds[0] > 0 && bounds[1] <= bounds[0] + 1, JSON.stringify(bounds));
          assert.deepEqual(errors, []);
          await page.close();
        });
        await t.test("search all projects and open the exact review at " + width, async () => {
          const page = await browser.newPage({
            reducedMotion: "reduce",
            viewport: { width, height: 740 },
          });
          const errors = [];
          page.setDefaultTimeout(4000);
          page.on("pageerror", (e) => errors.push(e.message));
          await page.route("**/*", (route) => route.abort());
          await page.setContent('<div id="root" data-inbox></div>');
          await page.addStyleTag({ content: css });
          await page.addScriptTag({ content: script });
          const search = page.getByPlaceholder("Search pull requests");
          await page.getByRole("button", { name: "Filters", exact: true }).click();
          await page.getByLabel("Involvement", { exact: true }).waitFor();
          const region = page.getByRole("region", { name: "All project pull requests" });
          const bounds = await region.evaluate((node) => [node.clientWidth, node.scrollWidth]);
          assert.ok(bounds[0] > 0 && bounds[1] <= bounds[0] + 1, JSON.stringify(bounds));
          await search.fill("titulo #29");
          await search.press("Enter");
          assert.equal(await page.locator("output").textContent(), "blue 29");
          assert.deepEqual(errors, []);
          await page.close();
        });
        await t.test("navigate, select, comment and mark viewed at " + width, async () => {
          const page = await browser.newPage({
            reducedMotion: "reduce",
            viewport: { width, height: 760 },
          });
          const errors = [];
          page.setDefaultTimeout(4000);
          page.on("pageerror", (e) => errors.push(e.message));
          await page.route("**/*", (route) => route.abort());
          await page.setContent('<div id="root"></div>');
          await page.addStyleTag({ content: css });
          await page.addScriptTag({ content: script });
          const button = (name) => page.getByRole("button", { name, exact: true });
          await button("Browse changed files").click();
          await page.getByLabel("Filter changed files").fill("other");
          await page.getByLabel("Filter changed files").press("Enter");
          await button("Comment on lines in src/other.ts").waitFor();
          assert.equal(await page.getByRole("navigation").isVisible(), width === 1100);
          const bounds = await page
            .locator(".misty-diff-view-head")
            .evaluateAll((rows) => rows.map((row) => [row.clientWidth, row.scrollWidth]));
          for (const [client, scroll] of bounds)
            assert.ok(client > 0 && scroll <= client + 1, JSON.stringify(bounds));
          const section = page.getByRole("region", { name: "Changes to src/other.ts" });
          const line = section.locator('[data-column-number="18"]').first();
          await line.hover();
          await section.locator("[data-gutter-utility-slot] button").first().click();
          const dialog = page.getByRole("dialog");
          assert.equal(await dialog.getByLabel("Line", { exact: true }).inputValue(), "18");
          await dialog.getByPlaceholder("Leave a review comment").fill("This is a local fixture.");
          await button("Post to GitHub").click();
          await page.getByText("This is a local fixture.", { exact: true }).waitFor();
          await page.getByRole("checkbox", { name: "Mark src/other.ts as viewed" }).click();
          await page.getByText("1/2 viewed").first().waitFor({ state: "attached" });
          await section.waitFor({ state: "detached" });
          await page.getByRole("checkbox", { name: "Unmark src/other.ts as viewed" }).click();
          await section.waitFor();
          assert.deepEqual(errors, []);
          await page.close();
        });
      }
    } finally {
      await browser.close();
    }
  });
}
