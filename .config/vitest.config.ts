import { availableParallelism } from "node:os";
import { resolve } from "node:path";
import { defineConfig } from "vitest/config";
import { mistyUiDir, SHARED_ALIASES, SHARED_DEDUPE } from "./vite.config.ts";

const rootDir = resolve(import.meta.dirname, "..");

export default defineConfig({
  root: resolve(rootDir, "desktop"),
  cacheDir: resolve(rootDir, "node_modules/.vite"),
  envDir: false,
  server: {
    fs: {
      allow: [process.cwd(), mistyUiDir],
    },
  },
  resolve: {
    dedupe: SHARED_DEDUPE,
    mainFields: ["module", "jsnext:main", "jsnext", "main"],
    alias: SHARED_ALIASES,
  },
  test: {
    server: { deps: { inline: [/[\\/]misty-ui[\\/]node_modules[\\/]/] } },
    environment: "jsdom",
    pool: "threads",
    // Printed straight away: a line sent to the main thread as a file closes fails the whole run.
    disableConsoleIntercept: true,
    execArgv: ["--no-experimental-webstorage"],
    maxWorkers: process.env.MISTY_SHARED_CPU
      ? Math.max(1, Math.floor(availableParallelism() / 2))
      : Math.max(1, Math.min(10, availableParallelism() - 3)),
    testTimeout: 15_000,
    include: ["src/**/*.test.{ts,tsx}", "src-tauri/page-script/*.test.ts", "../sdk/*/src/**/*.test.ts", "../core/**/*.test.ts", "../mobile/web/terminal/src/**/*.test.ts"],
    restoreMocks: true,
    setupFiles: ["./src/tests/setup.ts"],
    coverage: {
      provider: "v8",
      reporter: ["text-summary", "html", "json-summary"],
      reportsDirectory: resolve(rootDir, "coverage"),
      include: ["src/**/*.{ts,tsx}"],
      exclude: [
        "**/*.test.{ts,tsx}",
        "**/*.test_*.{ts,tsx}",
        "**/tests/**",
        "**/test/**",
        "**/misty-ui/**",
      ],
    },
  },
});
