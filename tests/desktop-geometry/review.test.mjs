// Use the real UI stylesheet and components without opening a desktop window or touching any user data.
import assert from "node:assert/strict";
import { checkGuestLinks } from "./check_guest_links.mjs";
import { checkWorkflows } from "./check_workflows.mjs";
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
      for (const width of [330, 620, 1100]) {
        await t.test("review, copy and revoke a guest link at " + width, () =>
          checkGuestLinks(browser, width, css, script),
        );
        await t.test("review a workflow and open its private thread at " + width, () =>
          checkWorkflows(browser, width, css, script),
        );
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
