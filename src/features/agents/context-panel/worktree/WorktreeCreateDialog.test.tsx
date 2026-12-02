import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { WorktreeListing } from "./worktree_api";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/shared/platform/native_invoke", () => native);
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "me" }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }),
}));
vi.mock("@/features/agents/engines/engines_api", () => ({ currentSpaceKey: () => "space-1" }));
vi.mock("@/features/agents/shared-folders/chat_folder", () => {
  const state = { byConversation: {}, loadProjects: vi.fn(async () => []), use: vi.fn() };
  return {
    useChatFolders: Object.assign((select: (value: typeof state) => unknown) => select(state), {
      getState: () => state,
    }),
  };
});

import { WorktreeCreateDialog } from "./WorktreeCreateDialog";
import { useWorktreeStore } from "./worktree_store";

const listing: WorktreeListing = {
  repository: "/repo/app",
  current: "main",
  worktrees: [
    { path: "/repo/app", branch: "main", head: "a", isMain: true, locked: false, prunable: false },
  ],
  branches: [
    { name: "main", isRemote: false },
    { name: "feature/old", isRemote: false },
    { name: "origin/main", isRemote: true },
  ],
};

const start = vi.fn();
const onOpenChange = vi.fn();

const show = () =>
  render(
    <WorktreeCreateDialog
      folder="/repo/app"
      conversationId="chat-1"
      listing={listing}
      open
      onOpenChange={onOpenChange}
    />,
  );

const createButton = () =>
  screen.getByRole("button", { name: "Create worktree" }) as HTMLButtonElement;
const pickTab = (name: string) => fireEvent.click(screen.getByRole("radio", { name }));
const typeInto = (label: string | RegExp, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });

beforeEach(() => {
  vi.useFakeTimers();
  native.invoke.mockReset().mockResolvedValue(undefined);
  start.mockReset();
  onOpenChange.mockReset();
  useWorktreeStore.setState({ pending: [], start });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const settle = async () => {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(450);
  });
};

it("creates a new branch from the chosen base and switches to it", () => {
  show();
  typeInto("Branch name", "feature/new");
  fireEvent.click(createButton());
  expect(start).toHaveBeenCalledWith(
    "/repo/app",
    {
      space: "space-1",
      branch: "feature/new",
      baseRef: "origin/main",
      prNumber: null,
      existingBranch: false,
    },
    expect.objectContaining({ conversationId: "chat-1" }),
  );
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it("refuses a name git won't take, and submits with ⌘↩ once it is fixed", () => {
  show();
  typeInto("Branch name", "bad name");
  expect(screen.getByRole("alert").textContent).toContain("isn't a valid branch name");
  expect(createButton().disabled).toBe(true);
  typeInto("Branch name", "good-name");
  fireEvent.keyDown(screen.getByLabelText("Branch name"), { key: "Enter", metaKey: true });
  expect(start).toHaveBeenCalledWith(
    "/repo/app",
    expect.objectContaining({ branch: "good-name" }),
    expect.anything(),
  );
});

it("checks out an existing branch that isn't already in use", () => {
  show();
  pickTab("Existing branch");
  expect(createButton().disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Branch" }));
  fireEvent.click(screen.getByText("feature/old"));
  fireEvent.click(createButton());
  expect(start).toHaveBeenCalledWith(
    "/repo/app",
    expect.objectContaining({ branch: "feature/old", existingBranch: true, baseRef: null }),
    expect.anything(),
  );
});

it("looks up a pull request and makes a branch named for it", async () => {
  native.invoke.mockImplementation(async (command: string) =>
    command === "project_worktree_resolve_pr"
      ? {
          number: 42,
          repo: "acme/app",
          degraded: false,
          title: "Fix login",
          author: "ana",
          additions: 10,
          deletions: 2,
          state: "MERGED",
          branchConflict: false,
          dirConflict: false,
        }
      : undefined,
  );
  show();
  pickTab("Pull request");
  typeInto(/Pull request number/, "nope");
  expect(screen.getByRole("alert").textContent).toContain("isn't a pull request number");
  typeInto(/Pull request number/, "#42");
  await settle();
  await settle();
  expect(screen.getByText("Fix login")).toBeTruthy();
  expect(screen.getByText("Merged")).toBeTruthy();
  expect(document.body.textContent).toContain("by ana into origin/main, +10 −2");
  fireEvent.click(createButton());
  expect(start).toHaveBeenCalledWith(
    "/repo/app",
    expect.objectContaining({ prNumber: 42, branch: expect.stringMatching(/^pr-42-fix-login/) }),
    expect.anything(),
  );
});

it("says why a pull request can't be used", async () => {
  native.invoke.mockImplementation(async (command: string, args: { input: string }) => {
    if (command !== "project_worktree_resolve_pr") return undefined;
    if (args.input === "1") throw new Error("not_github");
    if (args.input === "2") throw new Error("no_origin");
    if (args.input === "3") throw new Error("other");
    return {
      number: 4,
      repo: "acme/app",
      degraded: true,
      state: "CLOSED",
      branchConflict: true,
      dirConflict: true,
    };
  });
  show();
  pickTab("Pull request");
  typeInto(/Pull request number/, "1");
  await settle();
  expect(screen.getByRole("alert").textContent).toContain("isn't on GitHub");
  typeInto(/Pull request number/, "2");
  await settle();
  expect(screen.getByRole("alert").textContent).toContain("no origin remote");
  typeInto(/Pull request number/, "3");
  await settle();
  expect(screen.getByRole("alert").textContent).toContain("isn't a pull request number");
  typeInto(/Pull request number/, "4");
  await settle();
  expect(document.body.textContent).toContain("fetched as pull/4/head");
  expect(screen.getAllByRole("alert").map((alert) => alert.textContent)).toEqual([
    expect.stringContaining("already exists"),
    "The folder for it already exists",
  ]);
  expect(createButton().disabled).toBe(true);
  typeInto(/Pull request number/, "");
  expect(screen.queryByRole("alert")).toBeNull();
});
