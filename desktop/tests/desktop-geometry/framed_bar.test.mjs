// Real-browser geometry proof that FramedBar start and end slots never overlap at any width.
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
      entry: fileURLToPath(new URL("./framed_bar.tsx", import.meta.url)),
      name: "MistyFramedBarTest",
      formats: ["iife"],
    },
  },
});
const { output } = Array.isArray(buildResult) ? buildResult[0] : buildResult;
const css = output.find((file) => file.fileName.endsWith(".css")).source;
const script = output.find((file) => file.type === "chunk").code;

for (const engine of [webkit, chromium]) {
  test(engine.name() + " FramedBar non-overlapping layout", async (t) => {
    const browser = await engine.launch();
    try {
      for (const width of [320, 440, 560, 640, 750, 760, 900, 1200]) {
        await t.test("start and end never overlap at " + width + "px", async () => {
          const page = await browser.newPage({
            reducedMotion: "reduce",
            viewport: { width, height: 240 },
          });
          page.setDefaultTimeout(4000);
          const errors = [];
          page.on("pageerror", (e) => errors.push(e.message));
          await page.route("**/*", (route) => route.abort());
          await page.setContent('<div id="root"></div>');
          await page.addStyleTag({ content: css });
          await page.addScriptTag({ content: script });
          await page.getByRole("group", { name: "Crowded" }).waitFor();

          const geometry = await page.evaluate(() => {
            const clipRect = (el, clip) => {
              const r = el.getBoundingClientRect();
              const left = Math.max(r.left, clip.left);
              const right = Math.min(r.right, clip.right);
              const top = Math.max(r.top, clip.top);
              const bottom = Math.min(r.bottom, clip.bottom);
              return right > left && bottom > top ? { left, right, top, bottom } : null;
            };
            return [...document.querySelectorAll('[data-slot="framed-bar"]')].map((bar) => {
              const barRect = bar.getBoundingClientRect();
              const start = bar.querySelector('[data-slot="framed-bar-start"]');
              const end = bar.querySelector('[data-slot="framed-bar-end"]');
              const startRect = start?.getBoundingClientRect() ?? null;
              const endRect = end?.getBoundingClientRect() ?? null;
              const startOverflow = start ? getComputedStyle(start).overflowX : null;
              const endOverflow = end ? getComputedStyle(end).overflowX : null;
              const startControls =
                start && startRect
                  ? [...start.querySelectorAll('button, input, [role="radio"]')]
                      .map((el) => clipRect(el, startRect))
                      .filter(Boolean)
                  : [];
              const endControls =
                end && endRect
                  ? [...end.querySelectorAll('button, input, [role="radio"]')]
                      .map((el) => clipRect(el, endRect))
                      .filter(Boolean)
                  : [];
              let maxOverlap = 0;
              for (const a of startControls) {
                for (const b of endControls) {
                  const overlapX = Math.min(a.right, b.right) - Math.max(a.left, b.left);
                  const overlapY = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
                  if (overlapX > 0 && overlapY > 0) maxOverlap = Math.max(maxOverlap, overlapX);
                }
              }
              return {
                label: bar.getAttribute("aria-label") ?? "tools",
                barRect: { left: barRect.left, right: barRect.right, width: barRect.width },
                startRect: startRect && {
                  left: startRect.left,
                  right: startRect.right,
                  width: startRect.width,
                  scrollWidth: start.scrollWidth,
                  clientWidth: start.clientWidth,
                },
                endRect: endRect && {
                  left: endRect.left,
                  right: endRect.right,
                  width: endRect.width,
                },
                startOverflow,
                endOverflow,
                maxOverlap,
              };
            });
          });

          for (const bar of geometry) {
            if (!bar.startRect || !bar.endRect) continue;
            assert.notEqual(bar.startOverflow, "visible", JSON.stringify(bar));
            assert.notEqual(bar.endOverflow, "visible", JSON.stringify(bar));
            assert.ok(bar.startRect.width > 0 && bar.endRect.width > 0, JSON.stringify(bar));
            assert.ok(
              bar.startRect.right <= bar.endRect.left + 0.5,
              `start overlaps end at ${width}px: ${JSON.stringify(bar)}`,
            );
            assert.ok(
              bar.maxOverlap <= 0.5,
              `visible controls overlap by ${bar.maxOverlap}px at ${width}px: ${JSON.stringify(bar)}`,
            );
            assert.ok(
              bar.startRect.left >= bar.barRect.left - 0.5 &&
                bar.endRect.right <= bar.barRect.right + 0.5,
              `bar slots escaped container at ${width}px: ${JSON.stringify(bar)}`,
            );
          }

          const libBar = geometry.find((bar) => bar.label === "Library");
          assert.ok(libBar?.startRect, JSON.stringify(geometry));
          if (width >= 640) {
            assert.ok(
              libBar.startRect.scrollWidth <= libBar.startRect.clientWidth + 1,
              `Library Show choices clipped at ${width}px: ${JSON.stringify(libBar)}`,
            );
          }
          const inlineSearchVisible = await page
            .getByRole("searchbox", { name: "Search inline" })
            .isVisible();
          const stackedSearchVisible = await page
            .getByRole("searchbox", { name: "Search stacked" })
            .isVisible();
          assert.equal(inlineSearchVisible, width >= 760, `width=${width}`);
          assert.equal(stackedSearchVisible, width < 760, `width=${width}`);
          assert.deepEqual(errors, []);
          await page.close();
        });
      }
    } finally {
      await browser.close();
    }
  });
}
