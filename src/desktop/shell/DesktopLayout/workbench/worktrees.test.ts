import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { SpaceProject } from "@/features/spaces";
import { allowedWorkspaceRef, addWorktree, linkedRepositories, useWorktrees } from "./worktrees";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
afterEach(() => {
  cleanup();
  invoke.mockReset();
});
it("ignores stale, foreign, archived, and unlinked projects", () => {
  const local = { id: "here", name: "One", space_id: "s" };
  const projects = [
    local,
    { ...local, id: "other", space_id: "s2" },
    { ...local, id: "gone", archived_at: "now" },
    { ...local, id: "none" },
  ] as SpaceProject[];
  expect(
    linkedRepositories("s", projects, { here: "/work", other: "/other", gone: "/archive" }),
  ).toEqual([{ id: "here", name: "One", path: "/work" }]);
});
it("only creates simple child paths in an explicitly selected folder", async () => {
  for (const branch of ["../bad", "/root", "a/b", "-f", "test.lock", "topic..bad", "a\\b"])
    expect(() => addWorktree("user", "/repo", "/linked", branch)).toThrow();
  expect(invoke).not.toHaveBeenCalled();
  await addWorktree("user", "/repo", "/linked/", "topic");
  expect(invoke).toHaveBeenCalledWith("host_worktree_add", {
    account: "user",
    repo: "/repo",
    path: "/linked/topic",
    branch: "topic",
    newBranch: true,
    base: null,
  });
});
it("discards late results and keeps one rejected checkout from hiding other repositories", async () => {
  let finish!: (rows: unknown[]) => void;
  invoke
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    )
    .mockResolvedValueOnce([])
    .mockRejectedValueOnce(new Error("Not linked"))
    .mockResolvedValueOnce([{ branch: "updated" }]);
  const { result, rerender } = renderHook(
    (account) =>
      useWorktrees(account, [
        { id: "one", name: "One", path: "/one" },
        { id: "two", name: "Two", path: "/two" },
      ]),
    { initialProps: "prior" },
  );
  rerender("current");
  await waitFor(() => expect(result.current.busy).toBe(false));
  expect(result.current.rows[0]?.error).toBe("Not linked");
  expect(result.current.rows[1]?.worktrees[0]?.branch).toBe("updated");
  await act(async () => finish([{ branch: "private" }]));
  expect(result.current.rows[0]?.worktrees).toEqual([]);
  expect(invoke).toHaveBeenCalledTimes(4);
  rerender("");
  expect(result.current.rows).toEqual([]);
});
it("prevents branch and base argument injection and supports existing-branch worktrees", async () => {
  for (const base of ["-bad", "a..b", "../other", "branch.lock", "branch:ref", "invalid name"])
    expect(() => addWorktree("me", "/repo", "/trees", "review", { base })).toThrow();
  expect(() =>
    addWorktree("me", "/repo", "/trees", "review", { newBranch: false, base: "main" }),
  ).toThrow();
  expect(invoke).not.toHaveBeenCalled();
  await addWorktree("me", "/repo", "/trees", "review", { newBranch: false });
  expect(invoke).toHaveBeenCalledExactlyOnceWith("host_worktree_add", {
    account: "me",
    repo: "/repo",
    path: "/trees/review",
    branch: "review",
    newBranch: false,
    base: null,
  });
});
it("keeps branch prefixes in Git only and requires one displayed folder name", async () => {
  for (const branch of [
    "fix/../note",
    "fix//topic",
    "/root",
    "fix/-other",
    "fix/.hidden",
    "fix/test.lock",
  ]) {
    expect(() =>
      addWorktree("me", "/repo", "/trees", branch, { directory: branch.replaceAll("/", "-") }),
    ).toThrow();
  }
  expect(() =>
    addWorktree("me", "/repo", "/trees", "fix/topic", { directory: "unrelated" }),
  ).toThrow();
  expect(invoke).not.toHaveBeenCalled();
  await addWorktree("me", "/repo", "/trees", "fix/topic", { directory: "fix-topic" });
  expect(invoke).toHaveBeenCalledExactlyOnceWith("host_worktree_add", {
    account: "me",
    repo: "/repo",
    branch: "fix/topic",
    path: "/trees/fix-topic",
    newBranch: true,
    base: null,
  });
});

it("only offers branch names accepted by the existing checkout action", () => {
  expect(allowedWorkspaceRef("refs/remotes/origin/topic", "base")).toBe(true);
  expect(allowedWorkspaceRef("feature/local", "existing")).toBe(true);
  for (const name of ["bad..branch", "-f", "../../escape", "name.lock", "bad name", "a//b"]) {
    expect(allowedWorkspaceRef(name, "base")).toBe(false);
    expect(allowedWorkspaceRef(name, "existing")).toBe(false);
  }
  expect(invoke).not.toHaveBeenCalled();
});
