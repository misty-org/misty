import { describe, expect, it } from "vitest";
import { appsTools } from "./apps_tools";

describe("appsTools", () => {
  it("exposes no legacy brokered integration.* tools", () => {
    expect(Object.keys(appsTools)).toEqual([]);
  });
});
