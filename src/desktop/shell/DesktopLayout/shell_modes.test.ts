import { describe, expect, it } from "vitest";
import { dedicatedMode } from "./shell_modes";

describe("shell_modes", () => {
  it("resolves /hub and trailing-slash /work routes to workbench", () => {
    expect(dedicatedMode("/hub")).toBe("workbench");
    expect(dedicatedMode("/hub?tab=connectors")).toBe("workbench");
    expect(dedicatedMode("/work/")).toBe("workbench");
  });
});
