import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { WorkSidebarList } from "./WorkSidebarList";
import { groupWorkspaceAgents, WorkspaceAgentGroups } from "./WorkspaceAgentGroups";

vi.mock("./workspaces/workspace_session_view", () => ({ useWorkspaceSession: () => undefined }));
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({ openWorkPage: vi.fn() }));
vi.mock("./workspaces/catalog", () => ({ workspacePath: vi.fn() }));
beforeEach(() => {
  window.localStorage.clear();
});
afterEach(cleanup);

it("folds a repo on the right without opening it", () => {
  const onOpen = vi.fn();
  render(
    <TooltipProvider>
      <WorkSidebarList
        activity={{ id: "activity", title: "Activity", rows: [] }}
        activityCount={0}
        workspaces={{
          id: "workspaces",
          title: "Workspaces",
          rows: [
            { id: "repo", title: "Misty", count: 2, icon: null, onOpen },
            { id: "tree", title: "main", count: 0, icon: null, onOpen, depth: 1 },
          ],
        }}
      />
    </TooltipProvider>,
  );
  expect(screen.getByRole("heading", { name: "Workspaces 1" })).toBeTruthy();
  expect(screen.getByRole("heading", { name: "Activity 0" })).toBeTruthy();
  expect(screen.getByRole("separator", { name: "Resize Workspaces and Activity" })).toBeTruthy();
  const fold = screen.getByRole("button", { name: "Collapse Misty" });
  const repo = screen.getByRole("button", { name: "Misty" });
  expect(repo.querySelector('[data-slot="nav-row-count"]')?.textContent).toBe("2");
  expect(repo.parentElement?.lastElementChild).toBe(fold);
  expect(screen.getByRole("button", { name: "main" }).textContent).toBe("main0");
  fireEvent.click(fold);
  expect(screen.queryByText("main")).toBeNull();
  expect(onOpen).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Expand Misty" }));
  expect(screen.getByText("main")).toBeTruthy();
});

it("renders Workspaces, Activity, Bots by default and lets users reorder sections", () => {
  const { container } = render(
    <TooltipProvider>
      <WorkSidebarList
        workspaces={{ id: "workspaces", title: "Workspaces", rows: [] }}
        activity={{ id: "activity", title: "Activity", rows: [] }}
        activityCount={0}
        bots={{
          id: "bots",
          title: "Bots",
          rows: [{ id: "bot:b1", title: "Researcher", icon: null, onOpen: vi.fn() }],
        }}
      />
    </TooltipProvider>,
  );

  const sectionIds = () =>
    Array.from(container.querySelectorAll("[data-sidebar-section]")).map((el) =>
      el.getAttribute("data-sidebar-section"),
    );

  expect(sectionIds()).toEqual(["workspaces", "activity", "bots"]);
  fireEvent.click(screen.getByRole("button", { name: "Move Bots up" }));
  expect(sectionIds()).toEqual(["workspaces", "bots", "activity"]);
  expect(JSON.parse(window.localStorage.getItem("misty.work.sidebar-order.v1") || "[]")).toEqual([
    "workspaces",
    "bots",
    "activity",
  ]);
});

it("groups live workspace agents and active bots once while leaving shell sessions out", () => {
  const agent = {
    id: "a",
    agent: "codex",
    label: "Review",
    workspace: "repo",
    folder: "/repo",
    state: "blocked",
    binding: "bound",
  } as const;
  const card = {
    sessions: [agent, agent, { ...agent, id: "b", agent: null, label: "Shell" }],
    reveal: vi.fn(),
    stop: vi.fn(),
  };
  const { groups, count } = groupWorkspaceAgents(
    {
      groupBy: "none",
      items: [{ id: "repo", name: "Misty", status: "todo", lastActivityAt: 0, archived: false }],
    },
    new Map([["repo", card]]),
    [
      {
        botId: "b1",
        account: "acc_1",
        name: "Ops Bot",
        deviceId: "homelab-1",
        deviceName: "Homelab",
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: "sess_bot_1",
        archived: false,
        createdAt: 1,
        updatedAt: 1,
      },
    ],
    new Map([["sess_bot_1", "working"]]),
  );
  expect(count).toBe(2);
  render(
    <TooltipProvider>
      <WorkspaceAgentGroups scope="mine" onOpen={vi.fn()} groups={groups} />
    </TooltipProvider>,
  );
  expect(screen.getAllByText("Review")).toHaveLength(1);
  expect(screen.getAllByText("Ops Bot")).toHaveLength(1);
  expect(screen.queryByText("Shell")).toBeNull();
  const heading = screen.getByRole("button", { name: "Needs you" });
  const countLabel = heading.querySelector('[data-slot="nav-row-count"]');
  expect(countLabel?.textContent).toBe("1");
  expect(countLabel?.nextElementSibling?.tagName.toLowerCase()).toBe("svg");
  fireEvent.click(heading);
  expect(screen.queryByText("Review")).toBeNull();
  expect(screen.getByText("Working")).toBeTruthy();
  expect(screen.getByText("Idle")).toBeTruthy();
});
