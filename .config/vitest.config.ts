import { availableParallelism } from "node:os";
import { defineConfig } from "vitest/config";

export default defineConfig({
  root: new URL("../desktop", import.meta.url).pathname,
  cacheDir: new URL("../node_modules/.vite", import.meta.url).pathname,
  envDir: false,
  server: {
    fs: {
      allow: [
        process.cwd(),
        new URL("../../misty-ui", import.meta.url).pathname,
      ],
    },
  },
  resolve: {
    dedupe: [
      "react",
      "react-dom",
      "lucide-react",
      "yjs",
      "y-protocols",
      "react-resizable-panels",
      "prosemirror-model",
      "prosemirror-state",
      "prosemirror-transform",
      "prosemirror-view",
      "@tiptap/core",
      "@tiptap/pm",
      "@tiptap/y-tiptap",
    ],
    mainFields: ["module", "jsnext:main", "jsnext", "main"],
    alias: [
      { find: "@", replacement: new URL("../desktop/src", import.meta.url).pathname },
    ],
  },
  test: {
    server: { deps: { inline: [/[\\/]misty-ui[\\/]node_modules[\\/]/] } },
    environment: "jsdom",
    pool: "threads",
    execArgv: ["--no-experimental-webstorage"],
    maxWorkers: process.env.MISTY_SHARED_CPU
      ? Math.max(1, Math.floor(availableParallelism() / 2))
      : Math.max(1, Math.min(10, availableParallelism() - 3)),
    testTimeout: 15_000,
    include: ["src/**/*.test.{ts,tsx}", "../packages/{work,terminal}/src/**/*.test.ts"],
    restoreMocks: true,
    setupFiles: ["./src/tests/setup.ts"],
    coverage: {
      provider: "v8",
      reporter: ["text-summary", "html", "json-summary"],
      reportsDirectory: new URL("../coverage", import.meta.url).pathname,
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
