import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const world = vi.hoisted(() => ({
  agents: [] as { id: string; name: string; enabled: boolean; engine?: string }[],
  selected: "",
  apps: [] as { id: string; name: string }[],
}));

vi.mock("@/features/agents", () => ({
  AgentAvatar: ({ agent }: { agent?: { name: string } }) => (
    <i data-icon="agent">{agent?.name ?? "none"}</i>
  ),
  defaultAgentOf: (agents: { id: string }[]) => agents[0],
  usePersonalAgentsStore: (select: (state: Record<string, unknown>) => unknown) =>
    select({ agents: world.agents, selected: { global: world.selected } }),
}));
vi.mock("@/features/spaces", () => ({
  catalogLogoUrl: () => "",
  useRegistryApps: () => world.apps,
}));

const { WorkspaceTabIcon } = await import("./WorkspaceTabIcon");

function icon(surfaceId: string, route: string, placeholder = false) {
  const { container } = render(
    <WorkspaceTabIcon view={{ id: "v", surfaceId, route, placeholder } as never} />,
  );
  const mark = container.firstElementChild;
  return {
    kind: mark?.getAttribute("data-icon") ?? (mark?.tagName === "svg" ? "glyph" : mark?.tagName),
    text: container.textContent,
  };
}

beforeEach(() => {
  world.agents = [
    { id: "plain", name: "Plain", enabled: true },
    { id: "coder", name: "Coder", enabled: true, engine: "claude" },
  ];
  world.selected = "";
  world.apps = [];
});
afterEach(cleanup);

describe("a tab's icon", () => {
  it("shows nothing for a new tab or no tab", () => {
    expect(icon("agents", "/agents", true).kind).toBeUndefined();
    expect(render(<WorkspaceTabIcon />).container.textContent).toBe("");
  });

  it("wears the face of the tab's agent, or the agent a new chat would use", () => {
    expect(icon("agents", "/agents?agent=plain").text).toBe("Plain");
    cleanup();
    expect(icon("agents", "/agents").text).toBe("Coder");
    cleanup();
    world.selected = "plain";
    expect(icon("agents", "/agents").text).toBe("Plain");
  });

  it("wears an agent page's own glyph, or none for a page with no subject", () => {
    expect(icon("agents", "/agents?view=memory").kind).toBe("glyph");
    cleanup();
    expect(icon("agents", "/agents?view=hub").kind).toBeUndefined();
  });

  it("wears a Space page's glyph, or an app's own logo", () => {
    for (const route of [
      "/spaces",
      "/spaces/team/voice/v1",
      "/spaces/team/explore",
      "/spaces/team/tasks",
      "/spaces/team/artifacts",
      "/spaces/team/social/misty",
    ]) {
      expect(icon("space", route).kind).toBe("glyph");
      cleanup();
    }
    expect(icon("space", "/spaces/team/app/beepbox").kind).toBeUndefined();
    cleanup();
    world.apps = [{ id: "beepbox", name: "BeepBox" }];
    expect(icon("space", "/spaces/team/app/beepbox").text).toContain("B");
  });

  it("shows nothing for a surface it doesn't know", () => {
    expect(icon("other", "/other").kind).toBeUndefined();
  });
});
