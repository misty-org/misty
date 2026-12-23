import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { GitBranchCatalog } from "@misty/ui";
import { WorktreeDialog } from "./WorktreeDialog";
import { suggestedWorktreeBase } from "@misty/work/workspaces/worktree_names";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  choose: vi.fn(),
  branches: vi.fn(),
  created: vi.fn(),
  close: vi.fn(),
  prefs: { branchPrefix: "team/fix", startFromRemote: true },
}));
vi.mock("@/features/app-windows", () => ({ spaceWindow: () => ({ spaceId: "space" }) }));
vi.mock("@/features/settings", () => ({ useWorktreeDefaults: () => local.prefs }));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: { branches: local.branches },
}));
vi.mock("./workspaces/workspace_folder", () => ({ pickWorkspaceFolder: local.choose }));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));

const catalog: GitBranchCatalog = {
  current: "trunk",
  head: "abc",
  upstream: "refs/remotes/fork/releases/stable",
  branches: [
    { name: "origin/trunk", localName: "trunk", occupied: false, remote: true, oid: "one" },
    {
      name: "fork/releases/stable",
      localName: "releases/stable",
      occupied: false,
      remote: true,
      oid: "two",
    },
  ],
};
const repo = { id: "project", name: "Demo", path: "/checkout" };
const form = () => (
  <WorktreeDialog repo={repo} account="alice" onCreated={local.created} onClose={local.close} />
);
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;
const field = (name: string) => screen.getByRole("textbox", { name }) as HTMLInputElement;
const base = () => field("Start from");
const branch = () => field("Branch name");
const create = () => button("Create worktree");
beforeEach(() => {
  vi.resetAllMocks();
  local.prefs = { branchPrefix: "team/fix", startFromRemote: true };
  local.choose.mockResolvedValue({ path: "/linked" });
  local.branches.mockResolvedValue(catalog);
  local.invoke.mockResolvedValue({ path: "/linked/team-fix-topic" });
});
afterEach(cleanup);

it("uses only exact, locally available remote refs and handles detached, missing and malformed upstreams", () => {
  expect(suggestedWorktreeBase(catalog)).toBe(catalog.upstream);
  expect(suggestedWorktreeBase({ ...catalog, upstream: null })).toBe("refs/remotes/origin/trunk");
  for (const overrides of [
    { current: null },
    { upstream: "refs/remotes/fork/missing" },
    { upstream: "refs/heads/trunk" },
    { branches: catalog.branches.map((row) => ({ ...row, remote: false })) },
    {
      upstream: "refs/remotes/fork/../unsafe",
      branches: [{ ...catalog.branches[0]!, name: "fork/../unsafe" }],
    },
  ])
    expect(suggestedWorktreeBase({ ...catalog, ...overrides })).toBe("");
});

it("previews both defaults and requires a complete branch, an approved parent and explicit submit", async () => {
  render(form());
  await waitFor(() => expect(base().value).toBe(catalog.upstream));
  expect(branch().value).toBe("team/fix/");
  expect(local.branches).toHaveBeenCalledExactlyOnceWith("/checkout", "alice");
  expect(local.choose).not.toHaveBeenCalled();
  expect(local.invoke).not.toHaveBeenCalled();
  fireEvent.click(button("Choose linked parent folder"));
  await waitFor(() => expect(branch().disabled).toBe(false));
  expect(create().disabled).toBe(true);
  fireEvent.change(branch(), { target: { value: "team/fix/topic" } });
  expect(screen.getByText("/linked/team-fix-topic")).toBeTruthy();
  expect(local.invoke).not.toHaveBeenCalled();
  fireEvent.click(create());
  await waitFor(() => expect(local.created).toHaveBeenCalledOnce());
  expect(local.invoke).toHaveBeenCalledExactlyOnceWith("host_worktree_add", {
    account: "alice",
    repo: "/checkout",
    path: "/linked/team-fix-topic",
    branch: "team/fix/topic",
    newBranch: true,
    base: catalog.upstream,
  });
});

it("never overwrites the person's base while the branch list is loading", async () => {
  let finish!: (value: GitBranchCatalog) => void;
  local.branches.mockReturnValueOnce(
    new Promise<GitBranchCatalog>((resolve) => {
      finish = resolve;
    }),
  );
  render(form());
  fireEvent.change(base(), { target: { value: "refs/heads/local" } });
  fireEvent.change(branch(), { target: { value: "no-prefix" } });
  await act(async () => finish(catalog));
  expect(base().value).toBe("refs/heads/local");
  expect(branch().value).toBe("no-prefix");
  fireEvent.click(button("Cancel"));
  expect(local.close).toHaveBeenCalledOnce();
  expect(local.invoke).not.toHaveBeenCalled();
});

it("allows deliberately clearing a suggested base back to HEAD", async () => {
  render(form());
  await waitFor(() => expect(base().value).toBe(catalog.upstream));
  fireEvent.change(base(), { target: { value: "" } });
  expect(base().value).toBe("");
  fireEvent.change(branch(), { target: { value: "topic" } });
  fireEvent.click(button("Choose linked parent folder"));
  await waitFor(() => expect(create().disabled).toBe(false));
  fireEvent.click(create());
  await waitFor(() =>
    expect(local.invoke).toHaveBeenCalledWith(
      "host_worktree_add",
      expect.objectContaining({ base: null }),
    ),
  );
});

it("falls back to visible, editable HEAD when the local branch catalog is inaccessible", async () => {
  local.branches.mockRejectedValue(new Error("unavailable"));
  render(form());
  await screen.findByText(/Starting from HEAD/);
  expect(base().value).toBe("");
  expect(base().disabled).toBe(false);
  expect(local.invoke).not.toHaveBeenCalled();
});
