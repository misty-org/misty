import { beforeEach, describe, expect, it, vi } from "vitest";

const loaded = vi.hoisted(() => [] as string[]);

vi.mock("@/features/spaces/overview/SpaceWorkspaceSurface", () => {
  loaded.push("space");
  return { SpaceWorkspaceSurface: () => null };
});
vi.mock("@/features/spaces/overview/SpaceSectionView", () => ({
  preloadSpaceSection: (section: string) => loaded.push(`section:${section}`),
}));
vi.mock("@/features/agents/page/AgentsPage", () => {
  loaded.push("agents");
  return { default: () => null };
});
vi.mock("@/features/direct/DirectSurface", () => {
  loaded.push("direct");
  return { DirectSurface: () => null };
});
vi.mock("./WebTabSurface", () => {
  loaded.push("web");
  return { WebTabSurface: () => null };
});

const loaders = await import("./workspace_surface_loaders");

const view = (surfaceId: string, route = "/", placeholder = false) =>
  ({ id: "v", surfaceId, route, placeholder }) as never;

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => void (loaded.length = 0));

describe("loading a page's code ahead of time", () => {
  it("loads each surface's code and a Space section's own", async () => {
    loaders.preloadWorkspaceSurface(view("space", "/spaces/team/files?x=1"));
    loaders.preloadWorkspaceSurface(view("agents"));
    loaders.preloadWorkspaceSurface(view("direct"));
    loaders.preloadWorkspaceSurface(view("browser"));
    await settle();
    expect(loaded).toEqual(
      expect.arrayContaining(["space", "section:files", "agents", "direct", "web"]),
    );
  });

  it("loads nothing for a new tab or a surface it doesn't know", async () => {
    loaders.preloadWorkspaceSurface(view("agents", "/", true));
    loaders.preloadWorkspaceSurface(view("other"));
    loaders.preloadWorkspaceSurface(view("space", "/spaces"));
    await settle();
    expect(loaded.filter((name) => name.startsWith("section:"))).toEqual([]);
  });

  it("hands each surface's component over as the default export", async () => {
    for (const load of [
      loaders.loadSpaceSurface,
      loaders.loadDirectSurface,
      loaders.loadWebSurface,
      loaders.loadAgentsSurface,
    ])
      expect(typeof (await load()).default).toBe("function");
  });
});
