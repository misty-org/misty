import { useWorkspaceCheckoutStatus } from "./workspace_checkout_status";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useWorkspaceCards } from "./workspace_cards";
import { rememberSession, sessionKey } from "./workspace_sessions";
import type { WorkspaceCatalog } from "./catalog";

const f = vi.hoisted(() => ({
  read: vi.fn(),
  control: vi.fn(),
  reveal: vi.fn(),
  listen: vi.fn(async () => () => {}),
}));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ listen: f.listen }) }));
vi.mock("@/features/agents", () => ({
  readResourceSessions: f.read,
  controlResourceSession: f.control,
  TERMINAL_CLOSED_EVENT: "closed",
  useTerminalLive: () => ({ "mode-terminal-a": { agent: "claude", state: "blocked" } }),
}));
vi.mock("@/desktop/shell/DesktopLayout/floating_terminal_open", () => ({
  showFloatingTerminal: { run: f.reveal },
}));
vi.mock("./workspace_folder", () => ({ useWorkspaceFolders: () => ({ task: "/trees/linked" }) }));
afterEach(() => {
  cleanup();
  sessionStorage.removeItem(sessionKey("one", "task"));
  sessionStorage.removeItem(sessionKey("two", "task"));
});
it("only joins exact linked worktrees and terminals verified in this window and Space", async () => {
  const catalog: WorkspaceCatalog = {
    groupBy: "none",
    items: [{ id: "task", status: "todo", name: "A", projectId: "repo", lastActivityAt: 1 }],
  };
  const tree = { bare: false, prunable: false, main: false, detached: false };
  const repos = [
    {
      id: "repo",
      name: "Example",
      path: "/main",
      worktrees: [
        { ...tree, path: "/main", branch: "refs/heads/main" },
        { ...tree, path: "/trees/linked", branch: "refs/heads/topic" },
      ],
    },
  ];
  rememberSession(sessionKey("one", "task"), "mode-terminal-a");
  rememberSession(sessionKey("two", "task"), "mode-terminal-b");
  const terminal = {
    id: "mode-terminal-a",
    agent: "codex",
    state: "idle",
    label: "One",
    folder: "/trees/linked",
  };
  f.read
    .mockResolvedValueOnce([terminal, { ...terminal, id: "mode-terminal-c" }])
    .mockResolvedValueOnce([{ ...terminal, binding: "bound" }])
    .mockResolvedValueOnce([]);
  const { result, rerender } = renderHook((scope) => useWorkspaceCards(scope, catalog, repos), {
    initialProps: "one",
  });
  await waitFor(() => expect(result.current.get("task")?.sessions).toHaveLength(1));
  const card = result.current.get("task")!;
  expect(card.branch).toBe("topic");
  expect(card.sessions[0]).toMatchObject({
    id: "mode-terminal-a",
    agent: "claude",
    state: "blocked",
  });
  await act(async () => {
    await card.reveal(card.sessions[0]!);
  });
  await waitFor(() => expect(result.current.get("task")?.sessions[0]?.binding).toBe("bound"));
  await waitFor(() => expect(f.reveal).toHaveBeenCalledWith("one"));
  rerender("two");
  expect(result.current.get("task")?.sessions).toEqual([]);
  await waitFor(() => expect(f.read).toHaveBeenLastCalledWith("two"));
  card.reveal(card.sessions[0]!);
  expect(f.control).toHaveBeenCalledOnce();
});

it("uses live branch information only from mounted checkouts with an exact Space and path match", () => {
  const catalog: WorkspaceCatalog = {
    groupBy: "none",
    items: [{ id: "task", name: "Demo", status: "todo", lastActivityAt: 1 }],
  };
  const { result } = renderHook(() => useWorkspaceCards("one", catalog));
  const checkout = renderHook(
    ({ scope, path, branch }) =>
      useWorkspaceCheckoutStatus(
        scope,
        "task",
        path,
        {
          path,
          git: {
            repo_root: path,
            repo_name: "example",
            branch,
            bare: false,
            linked_worktree: true,
            ahead: 0,
            behind: 0,
          },
        },
        false,
      ),
    { initialProps: { scope: "two", path: "/trees/linked", branch: "main" } },
  );
  expect(result.current.get("task")?.branch).toBeUndefined();
  checkout.rerender({ scope: "one", path: "/another", branch: "topic" });
  expect(result.current.get("task")?.branch).toBeUndefined();
  checkout.rerender({ scope: "one", path: "/trees/linked", branch: "refs/heads/feature" });
  expect(result.current.get("task")?.branch).toBe("feature");
  checkout.rerender({ scope: "one", path: "/trees/linked", branch: "next" });
  expect(result.current.get("task")?.branch).toBe("next");
  checkout.unmount();
  expect(result.current.get("task")?.branch).toBeUndefined();
});

it("updates cards after starting or stopping without reopening the sidebar or replaying a stale row", async () => {
  const catalog: WorkspaceCatalog = {
    groupBy: "none",
    items: [{ id: "task", status: "todo", name: "Local", lastActivityAt: 1 }],
  };
  const terminal = {
    id: "mode-terminal-a",
    agent: "claude",
    state: "blocked",
    label: "Build",
    folder: "/trees/linked",
    binding: "pending",
  };
  const { result } = renderHook(() => useWorkspaceCards("one", catalog));
  f.read.mockResolvedValue([terminal]);
  expect(result.current.get("task")?.sessions).toEqual([]);
  act(() => rememberSession(sessionKey("one", "task"), terminal.id));
  await waitFor(() => expect(result.current.get("task")?.sessions).toHaveLength(1));
  const card = result.current.get("task")!;
  const session = card.sessions[0]!;
  await act(async () => {
    await card.stop(session);
  });
  expect(result.current.get("task")?.sessions).toEqual([]);
  expect(f.control).toHaveBeenCalledWith("one", session, "end", expect.any(Function));
  await expect(card.reveal(session)).resolves.toBe(false);
});
