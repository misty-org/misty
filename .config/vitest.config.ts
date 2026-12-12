import { availableParallelism } from "node:os";
import { defineConfig } from "vitest/config";

export default defineConfig({
  envDir: false,
  server: {
    fs: {
      allow: [
        process.cwd(),
        new URL("../../misty-ui", import.meta.url).pathname,
        new URL("../../misty-sdk", import.meta.url).pathname,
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
      "lib0",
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
      { find: "@", replacement: new URL("../src", import.meta.url).pathname },
      { find: /^@canvas-engine\//, replacement: `${new URL("../packages/canvas", import.meta.url).pathname}/` },
      {
        find: /^@misty\/sdk$/,
        replacement: new URL("../../misty-sdk/packages/sdk/src/index.ts", import.meta.url).pathname,
      },
      {
        find: /^@misty\/sdk\/mcp-apps$/,
        replacement: new URL("../../misty-sdk/packages/sdk/src/mcp_apps.ts", import.meta.url).pathname,
      },
      {
        find: /^@misty\/sdk\/text\/tiptap$/,
        replacement: new URL("../../misty-sdk/packages/sdk/src/text/tiptap.ts", import.meta.url).pathname,
      },
      {
        find: /^@misty\/sdk\/(text|canvas|table|timeline)$/,
        replacement: new URL("../../misty-sdk/packages/sdk/src", import.meta.url).pathname + "/$1/index.ts",
      },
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
    include: ["src/**/*.test.{ts,tsx}"],
    restoreMocks: true,
    setupFiles: ["./src/tests/setup.ts"],
    coverage: {
      provider: "v8",
      reporter: ["text-summary", "html", "json-summary"],
      reportsDirectory: "coverage",
      include: ["src/**/*.{ts,tsx}"],
      exclude: [
        "**/*.test.{ts,tsx}",
        "**/*.test_*.{ts,tsx}",
        "**/tests/**",
        "**/test/**",
        "**/misty-ui/**",
        "**/misty-sdk/**",
      ],
    },
  },
});
