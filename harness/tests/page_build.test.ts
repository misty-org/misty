// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { buildPageScript, pageScripts } from "../scripts/build_page";

describe("page scripts", () => {
  it("are built from their TypeScript: run npm run build:page after changing one", () => {
    for (const script of pageScripts()) {
      expect(readFileSync(script.output, "utf8"), script.output).toBe(buildPageScript(script.source));
    }
  });
});
