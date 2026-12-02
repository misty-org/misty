import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  pr: null as unknown,
  skills: { skills: [] as { targets: string[] }[], targets: [] as { id: string }[] },
  inventory: null as unknown,
  pendingId: undefined as string | undefined,
  setEnabled: vi.fn(),
  openLink: vi.fn(),
  openHub: vi.fn(),
  runScript: vi.fn(),
  load: vi.fn(),
  scripts: {} as Record<string, { id: string; label: string; script: string }[]>,
  pullRequest: vi.fn(),
}));

vi.mock("@/api/cache/cached_resource", () => ({
  useCachedResource: (key: string | null, loader: () => unknown) => {
    if (key) loader();
    return { data: key ? m.pr : undefined };
  },
}));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewId: () => "view-1" }));
vi.mock("@/features/engine-config/mcp", () => ({
  readonlyReasonText: () => "Set by your company",
  useMcpInventory: () => ({
    inventory: m.inventory,
    pendingId: m.pendingId,
    setEnabled: m.setEnabled,
  }),
}));
vi.mock("@/features/engine-config/skills", () => ({ useInstalledSkills: () => m.skills }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: m.openLink }));
vi.mock("@/features/agents/hub/agents_hub_store", () => ({ openAgentsHub: m.openHub }));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("./git/git_api", () => ({ gitAPI: { pullRequest: m.pullRequest } }));
vi.mock("./launch-script/launch_scripts", () => {
  const useLaunchScripts = (select: (s: { byFolder: typeof m.scripts }) => unknown) =>
    select({ byFolder: m.scripts });
  useLaunchScripts.getState = () => ({ load: m.load });
  return { useLaunchScripts };
});
vi.mock("./launch-script/run_launch_script", () => ({ runLaunchScript: m.runScript }));

import { ContextSources, McpServers, StartCommandRows, TurnStats } from "./SessionSections";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";

const setChats = (chats: unknown[]) =>
  (useMistyStore as unknown as { setState: (s: object) => void }).setState({
    conversations: chats,
  });

beforeEach(() => {
  m.pr = null;
  m.skills = { skills: [], targets: [] };
  m.inventory = null;
  m.pendingId = undefined;
  m.scripts = {};
  for (const fn of [m.setEnabled, m.openLink, m.openHub, m.runScript, m.load, m.pullRequest])
    fn.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("StartCommandRows", () => {
  it("lists the folder's start commands and runs one in the chat's terminal", () => {
    m.scripts = {
      "/repo": [
        { id: "a", label: "Dev server", script: "npm run dev" },
        { id: "b", label: "", script: "make" },
      ],
    };
    render(<StartCommandRows conversationId="" folder="/repo" />);
    expect(m.load).toHaveBeenCalledWith("/repo");
    expect(screen.getByText("make")).toBeTruthy();
    fireEvent.click(screen.getByText("Dev server"));
    expect(m.runScript).toHaveBeenCalledWith("new:view-1", "/repo", m.scripts["/repo"]![0]);
  });
});

describe("ContextSources", () => {
  it("shows nothing without a pull request or skills", () => {
    const { container } = render(<ContextSources engine="misty" folder="/repo" branch="main" />);
    expect(container.textContent).toBe("");
  });

  it("shows the branch's pull request, its issues and the engine's skills", () => {
    m.pr = {
      number: 12,
      title: "Fix login",
      state: "OPEN",
      url: "https://github.com/o/r/pull/12",
      draft: false,
      checks: "failing",
      issues: [
        { number: 3, title: "Login broken", state: "OPEN", url: "https://github.com/o/r/issues/3" },
        { number: 4, state: "CLOSED" },
      ],
    };
    m.skills = {
      targets: [{ id: "claude" }],
      skills: [{ targets: ["claude"] }, { targets: ["codex"] }],
    };
    render(<ContextSources engine="claude" folder="/repo" branch="main" />);
    expect(screen.getByText("2 issues and 1 PR")).toBeTruthy();
    expect(screen.getByText("Checks failing")).toBeTruthy();
    expect(screen.getByText("Issue #4")).toBeTruthy();
    expect(screen.getByText("Closed")).toBeTruthy();
    fireEvent.click(screen.getByText("#3 Login broken"));
    expect(m.openLink).toHaveBeenCalledWith("https://github.com/o/r/issues/3");
    fireEvent.click(screen.getByText("#12 Fix login"));
    expect(m.openLink).toHaveBeenCalledWith("https://github.com/o/r/pull/12");
    fireEvent.click(screen.getByText("Skills"));
    expect(m.openHub).toHaveBeenCalledWith("skills");
    expect(screen.getByText("1")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Context sources/ }));
    expect(screen.queryByText("Skills")).toBeNull();
  });

  it.each([
    [{ state: "MERGED" }, "Merged"],
    [{ state: "CLOSED" }, "Closed"],
    [{ checks: "pending" }, "Checks running"],
    [{ checks: "passing" }, "Checks passing"],
    [{ draft: true }, "Draft"],
    [{}, "Open"],
  ])("says a pull request with %j is %s", (extra, words) => {
    m.pr = { number: 1, title: "T", state: "OPEN", url: "u", draft: false, issues: [], ...extra };
    render(<ContextSources engine="misty" folder="/repo" branch="b" />);
    expect(screen.getByText("1 PR")).toBeTruthy();
    expect(screen.getByText(words)).toBeTruthy();
  });
});

describe("McpServers", () => {
  const entry = (id: string, name: string, extra: Record<string, unknown> = {}) => ({
    id,
    name,
    scope: "user",
    enabled: true,
    writable: true,
    ...extra,
  });

  it("shows nothing for Misty itself or an engine with no servers", () => {
    m.inventory = {
      engines: [{ id: "claude", support: "none", config: { entries: [entry("a", "x")] } }],
    };
    const { container, rerender } = render(<McpServers engine="claude" folder="/repo" />);
    expect(container.textContent).toBe("");
    rerender(<McpServers engine="misty" folder="/repo" />);
    expect(container.textContent).toBe("");
  });

  it("lists the engine's servers, turns one off and opens them all", () => {
    m.inventory = {
      engines: [
        {
          id: "claude",
          support: "full",
          config: {
            entries: [
              entry("a", "github"),
              entry("b", "files", { scope: "user" }),
              entry("c", "files", { scope: "project", enabled: false }),
              entry("d", "locked", { writable: false }),
            ],
          },
        },
      ],
    };
    render(<McpServers engine="claude" folder="/repo" />);
    expect(screen.getByText("3/4")).toBeTruthy();
    expect(screen.getByText("files (project)")).toBeTruthy();
    expect((screen.getByRole("switch", { name: "locked on" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
    fireEvent.click(screen.getByRole("switch", { name: "github on" }));
    expect(m.setEnabled).toHaveBeenCalledWith(expect.objectContaining({ id: "a" }), false);
    fireEvent.click(screen.getByText("All MCP servers"));
    expect(m.openHub).toHaveBeenCalledWith("mcp");
  });
});

describe("TurnStats", () => {
  it("shows nothing before a turn has ended", () => {
    setChats([{ id: "c1", messages: [{ role: "assistant", state: "streaming" }] }]);
    const { container } = render(<TurnStats conversationId="c1" />);
    expect(container.textContent).toBe("");
  });

  it("opens to the chat's turn figures", () => {
    setChats([
      {
        id: "c1",
        messages: [
          { role: "user", state: "completed" },
          {
            role: "assistant",
            state: "completed",
            durationMs: 2000,
            usage: { input: 100, output: 50, reasoning: 20, costUsd: 0.5 },
          },
          { role: "assistant", state: "failed", durationMs: 4000, usage: { costUsd: 0.25 } },
        ],
      },
    ]);
    render(<TurnStats conversationId="c1" />);
    expect(screen.getByText("2 turns")).toBeTruthy();
    expect(screen.queryByText("Replies")).toBeNull();
    act(() => fireEvent.click(screen.getByRole("button", { name: /Turn stats/ })));
    expect(screen.getByText("1 finished, 1 stopped")).toBeTruthy();
    for (const label of [
      "Last turn",
      "Average turn",
      "Longest turn",
      "Last turn tokens",
      "Reasoning",
      "Cost per turn",
    ])
      expect(screen.getByText(label)).toBeTruthy();
    expect(screen.getByText("$0.38")).toBeTruthy();
  });

  it("counts a single finished turn plainly", () => {
    setChats([{ id: "c1", messages: [{ role: "assistant", state: "completed" }] }]);
    render(<TurnStats conversationId="c1" />);
    fireEvent.click(screen.getByRole("button", { name: /Turn stats/ }));
    expect(screen.getByText("1 turn")).toBeTruthy();
    expect(screen.getByText("1")).toBeTruthy();
  });
});
