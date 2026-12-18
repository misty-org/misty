import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ResourceSession } from "@misty/ui";
import { getWorktreeTabLayout, openWorktreeTab } from "./workspace_tab_groups";
import { WorkspaceTabContent } from "./WorkspaceTabContent";

const host = vi.hoisted(() => ({
  mountedCount: 0,
  unmountedCount: 0,
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents", () => ({
  openWorkspaceAgent: vi.fn(),
  useTerminalChat: () => ({
    actions: { showingChat: false, toggleNativeChat: vi.fn() },
    control: null,
    view: <div data-testid="chat-projection">Chat projection</div>,
  }),
  TerminalView: ({ id, projection }: { id: string; projection?: React.ReactNode }) => {
    return (
      <div data-testid="terminal-view" data-terminal-id={id}>
        {projection ?? <span>Raw PTY</span>}
      </div>
    );
  },
}));

describe("WorkspaceTabContent", () => {
  afterEach(cleanup);

  it("attaches a terminal tab to a running daemon session", () => {
    const scope = "acct:default:win:content-1";
    const workspaceId = "local-22222222-2222-2222-2222-222222222222";
    const tab = openWorktreeTab(scope, workspaceId, { kind: "terminal", title: "Terminal" });
    const groupId = getWorktreeTabLayout(scope, workspaceId).focusedGroupId;
    const sessions: ResourceSession[] = [
      {
        id: "mode-terminal-1",
        label: "Build shell",
        state: "working",
        kind: "terminal",
      } as unknown as ResourceSession,
    ];

    const { rerender } = render(
      <WorkspaceTabContent
        scope={scope}
        workspaceId={workspaceId}
        groupId={groupId}
        tab={tab}
        folder="/work/repo"
        sessions={sessions}
        onCloseTab={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByText("Build shell"));
    const updated = getWorktreeTabLayout(scope, workspaceId).groups[groupId]!.tabs[0]!;
    expect(updated.target).toBe("mode-terminal-1");

    rerender(
      <WorkspaceTabContent
        scope={scope}
        workspaceId={workspaceId}
        groupId={groupId}
        tab={updated}
        folder="/work/repo"
        sessions={sessions}
        onCloseTab={vi.fn()}
      />,
    );
    expect(screen.getByTestId("terminal-view").getAttribute("data-terminal-id")).toBe(
      "mode-terminal-1",
    );
  });

  it("keeps TerminalView mounted while toggling Chat and Terminal on agent-session tabs", () => {
    const scope = "acct:default:win:content-2";
    const workspaceId = "local-33333333-3333-3333-3333-333333333333";
    const tab = openWorktreeTab(scope, workspaceId, {
      kind: "agent-session",
      title: "Claude Code",
      target: "mode-terminal-agent-1",
      viewMode: "chat",
    });
    const groupId = getWorktreeTabLayout(scope, workspaceId).focusedGroupId;

    const { rerender } = render(
      <WorkspaceTabContent
        scope={scope}
        workspaceId={workspaceId}
        groupId={groupId}
        tab={tab}
        folder="/work/repo"
        sessions={[]}
        onCloseTab={vi.fn()}
      />,
    );

    const terminalNode = screen.getByTestId("terminal-view");
    expect(screen.getByTestId("chat-projection")).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: "Terminal" }));
    const updated = getWorktreeTabLayout(scope, workspaceId).groups[groupId]!.tabs[0]!;
    expect(updated.viewMode).toBe("terminal");

    rerender(
      <WorkspaceTabContent
        scope={scope}
        workspaceId={workspaceId}
        groupId={groupId}
        tab={updated}
        folder="/work/repo"
        sessions={[]}
        onCloseTab={vi.fn()}
      />,
    );
    expect(screen.getByTestId("terminal-view")).toBe(terminalNode);
    expect(screen.getByText("Raw PTY")).toBeTruthy();
    expect(host.mountedCount).toBe(0);
  });
});
