// Production worker assets, in memory. Only serves this test on an ephemeral loopback port.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { once } from "node:events";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";
import { chromium, webkit } from "@playwright/test";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const buildResult = await build({
  configFile: false,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  logLevel: "error",
  plugins: [react()],
  resolve: {
    dedupe: ["react", "react-dom"],
    alias: {
      "@plugin-protocol": here("../../packages/plugin-protocol"),
      "@": here("../../src"),
    },
  },
  worker: { format: "es" },
  build: { write: false, rollupOptions: { input: here("./editor.ts") } },
});
const { output } = Array.isArray(buildResult) ? buildResult[0] : buildResult;
const entry = output.find((file) => file.isEntry);
for (const engine of [webkit, chromium]) {
  test(engine.name() + " applies TextMate tokens, re-highlights and removes them", async () => {
    const browser = await engine.launch();
    const server = createServer((request, response) => {
      const asset = output.find((f) => "/" + f.fileName === request.url);
      if (request.url === "/") {
        response.setHeader("Content-Type", "text/html");
        response.setHeader(
          "Content-Security-Policy",
          "script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:",
        );
        response.end(
          '<!doctype html><body><script type="module" src="/' +
            entry.fileName +
            '"></script></body>',
        );
      } else if (asset) {
        response.setHeader("Content-Type", "text/javascript");
        response.end(asset.code ?? asset.source);
      } else response.writeHead(404).end();
    });
    try {
      server.listen(0, "127.0.0.1");
      await once(server, "listening");
      const page = await browser.newPage();
      const errors = [];
      page.on("pageerror", (e) => errors.push(e.message));
      page.setDefaultTimeout(8000);
      await page.goto("http://127.0.0.1:" + server.address().port + "/");
      try {
        const keyword = page.locator(".cm-line .text-tone-violet");
        await keyword.nth(1).waitFor();
        assert.deepEqual(await keyword.allTextContents(), ["let", "let"]);
        await page.evaluate(() => window.edit());
        await page.locator(".text-tone-orange").filter({ hasText: "456" }).waitFor();
        assert.deepEqual(await keyword.allTextContents(), ["const"]);
        await page.evaluate(() => window.comment());
        await page.locator(".cm-line .italic").waitFor();
        assert.equal(await keyword.count(), 0);
        assert.equal(await page.evaluate(() => window.disable()), true);
        assert.equal(await page.locator(".cm-line .italic").count(), 0);
        assert.match(await page.locator(".cm-line").textContent(), /^\/\/ const count = 456/);
      } finally {
        assert.deepEqual(errors, []);
      }
    } finally {
      server.close();
      await browser.close();
    }
  });
}
