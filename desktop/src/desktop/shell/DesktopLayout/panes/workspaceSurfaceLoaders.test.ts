import { describe, expect, it, vi } from "vitest";

vi.mock("@/features/spaces/overview/SpaceWorkspaceSurface", () => ({
  SpaceWorkspaceSurface: () => null,
}));

const loaders = await import("./workspaceSurfaceLoaders");

describe("loading a page's code ahead of time", () => {
  it("hands each surface's component over as the default export", async () => {
    expect(typeof (await loaders.loadSpaceSurface()).default).toBe("function");
  });
});
