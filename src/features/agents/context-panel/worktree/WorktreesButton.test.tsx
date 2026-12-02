import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  resource: { data: undefined as unknown, error: undefined as unknown, reload: vi.fn() },
  projects: [] as { path: string }[],
  use: vi.fn(),
}));

vi.mock("@/api/cache/cached_resource", () => ({ useCachedResource: () => m.resource }));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolders: { getState: () => ({ use: m.use }) },
  useProjectFolders: () => m.projects,
}));
vi.mock("./worktree_api", () => ({ worktreeAPI: { list: vi.fn() } }));
vi.mock("./worktree_store", async () => {
  const { create } = await import("zustand");
  return {
    ensureWorktreeEvents: vi.fn(),
    useWorktreeStore: create(() => ({
      revision: 0,
      notice: "",
      noticeTone: "info",
      pending: [] as unknown[],
      clearNotice: vi.fn(),
    })),
  };
});
vi.mock("./WorktreeCreateDialog", () => ({
  WorktreeCreateDialog: () => <div role="dialog">Create worktree</div>,
}));
vi.mock("./DeleteWorktreeDialog", () => ({
  DeleteWorktreeDialog: (props: { worktree: { path: string } }) => (
    <div role="dialog">Remove {props.worktree.path}</div>
  ),
}));
vi.mock("./WorktreeProgressRow", () => ({
  WorktreeProgressRow: () => <div>Creating a worktree</div>,
}));

import { WorktreesButton } from "./WorktreesButton";
import { useWorktreeStore } from "./worktree_store";

const listing = {
  repository: "/repo",
  current: "main",
  branches: [],
  worktrees: [
    { path: "/repo", branch: "main", head: "a", isMain: true, locked: false, prunable: false },
    {
      path: "/wt/feature",
      branch: "feature",
      head: "b",
      isMain: false,
      locked: false,
      prunable: false,
    },
    { path: "/wt/old", branch: null, head: "c", isMain: false, locked: true, prunable: true },
    { path: "/wt/stranger", branch: "x", head: "d", isMain: false, locked: false, prunable: false },
  ],
};

const openPopover = () => fireEvent.click(screen.getByRole("button", { name: "Worktrees" }));

beforeEach(() => {
  m.resource = { data: listing, error: undefined, reload: vi.fn() };
  m.projects = [{ path: "/repo" }, { path: "/wt/feature" }];
  m.use.mockReset().mockResolvedValue(undefined);
  (useWorktreeStore as unknown as { setState(s: object): void }).setState({ pending: [] });
});
afterEach(cleanup);

describe("WorktreesButton", () => {
  it("lists the worktrees and moves the chat into a linked one", async () => {
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    expect(await screen.findByText("repo")).toBeTruthy();
    expect(screen.getByText("main")).toBeTruthy();
    expect(screen.getByText("old")).toBeTruthy();
    expect(screen.getByText("Missing")).toBeTruthy();
    expect(m.resource.reload).toHaveBeenCalled();
    fireEvent.click(screen.getByText("feature"));
    expect(m.use).toHaveBeenCalledWith("c1", "/wt/feature");
  });

  it("leaves the current, missing and unlinked worktrees unpickable", async () => {
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    fireEvent.click(await screen.findByText("x"));
    fireEvent.click(screen.getByText("repo"));
    expect(m.use).not.toHaveBeenCalled();
    expect((screen.getByRole("button", { name: "Remove old" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("opens the dialogs to make or remove a worktree", async () => {
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    fireEvent.click(await screen.findByRole("button", { name: "Remove feature" }));
    expect(screen.getByText("Remove /wt/feature")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "New worktree" }));
    expect(screen.getByText("Create worktree")).toBeTruthy();
  });

  it("shows worktrees being made and why the list failed", async () => {
    (useWorktreeStore as unknown as { setState(s: object): void }).setState({
      pending: [{ creationId: "x", folder: "/repo" }],
    });
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    expect(await screen.findByText("Creating a worktree")).toBeTruthy();
    cleanup();
    m.resource = { data: undefined, error: new Error("Not a git repository"), reload: vi.fn() };
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    expect(await screen.findByText("Not a git repository")).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "New worktree" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("shows placeholders while the list loads", async () => {
    m.resource = { data: undefined, error: undefined, reload: vi.fn() };
    render(<WorktreesButton folder="/repo" conversationId="c1" />);
    openPopover();
    expect(await screen.findByRole("status", { name: "Worktrees" })).toBeTruthy();
  });
});
