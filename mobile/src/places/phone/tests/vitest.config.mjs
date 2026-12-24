import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// The phone app's tests of what needs no phone.
const src = fileURLToPath(new URL("../../..", import.meta.url));
export default defineConfig({
  root: src,
  resolve: { alias: { "@": src.replace(/\/$/, "") } },
  test: { setupFiles: [fileURLToPath(new URL("./setup.ts", import.meta.url))], include: ["**/*.test.ts"], maxWorkers: 4 },
});
