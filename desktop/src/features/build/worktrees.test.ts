import { afterEach, expect, it, vi } from "vitest";
import { allowedWorkspaceRef, addWorktree } from "./worktrees";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@api/native/invoke", () => ({ invoke }));
afterEach(() => {
  invoke.mockReset();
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
