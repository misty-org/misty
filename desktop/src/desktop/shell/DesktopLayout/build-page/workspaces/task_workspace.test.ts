import { beforeEach, expect, it, vi } from "vitest";
import { slugifyForWorkspaceName } from "@misty/work/workspaces/workspace_name";
import {
  archiveBuildThread,
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import type { WorkspaceCatalog } from "./catalog";
import {
  repositoryWorkspaceActions,
  startTrackerThread,
  taskWorkspaceActions,
} from "./task_workspace";

const host = vi.hoisted(() => ({
  open: vi.fn(),
  admit: vi.fn(),
  pick: vi.fn(),
  place: vi.fn(async () => {}),
  byProjectId: {} as Record<string, string>,
  workspace: vi.fn(),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: host.open }));
vi.mock("@/features/spaces", () => ({
  useProjectRepositoryStore: { getState: () => ({ byProjectId: host.byProjectId }) },
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/RepositoryTreeSection", () => ({
  admitLocalFolder: host.admit,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces_helpers", () => ({
  pickWorkspaceDirectory: host.pick,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/machine/run_place", () => ({
  takeFolderPlace: host.place,
}));
vi.mock("./workspace_thread", () => ({
  workspaceThread: vi.fn(),
  workspaceThreadPath: host.workspace,
}));

const task = {
  id: "abc",
  teamId: "alpha",
  key: "AL-1",
  title: "Closing the Café’s / dashboard",
};
const catalog: WorkspaceCatalog = { groupBy: "none", items: [] };
const folder = { id: "repo-shop", path: "/shop", isGit: true };
let owner: { account: string; scope: string };
const threads = () => getBuildThreadsState(owner.scope).threads;
const actions = (items = catalog.items) =>
  taskWorkspaceActions(owner, threads(), { ...catalog, items })(task);

beforeEach(() => {
  vi.clearAllMocks();
  owner = { account: "me", scope: JSON.stringify(["me", crypto.randomUUID(), "w", "global"]) };
  host.byProjectId = { alpha: "/shop" };
  host.admit.mockResolvedValue(folder);
  host.pick.mockResolvedValue(folder);
});

it("starts an unsent thread in the team's folder, linked to its task", async () => {
  const action = actions();
  expect(action.attached).toBe(false);
  expect(threads()).toEqual([]);
  action.onClick();
  await vi.waitFor(() => expect(host.open).toHaveBeenCalledOnce());
  const [thread] = threads();
  expect(host.admit).toHaveBeenCalledExactlyOnceWith("me", owner.scope, "/shop");
  expect(thread).toMatchObject({
    folderId: "repo-shop",
    checkoutPath: "/shop",
    worktreeMode: "local",
    title: "AL-1 Closing the Café’s / dashboard",
    customTitle: true,
    task: { id: "abc", teamId: "alpha" },
    started: false,
  });
  expect(host.place).toHaveBeenCalledOnce();
  expect(host.open).toHaveBeenCalledWith(buildThreadPath(thread!.id));
});

it("asks for a folder when the team has none, and starts nothing without one", async () => {
  host.byProjectId = {};
  host.pick.mockResolvedValue(undefined);
  actions().onClick();
  await vi.waitFor(() => expect(host.pick).toHaveBeenCalledOnce());
  expect(threads()).toEqual([]);
  expect(host.open).not.toHaveBeenCalled();
});

it("opens the thread a task has, and skips archived ones and other teams", () => {
  const input = { folderId: "repo-shop", folderPath: "/shop" };
  createBuildThread(owner.scope, { ...input, task: { id: "abc", teamId: "other" } });
  const { id } = createBuildThread(owner.scope, { ...input, task: { id: "abc", teamId: "alpha" } });
  const action = actions();
  expect(action.attached).toBe(true);
  action.onClick();
  expect(host.open).toHaveBeenCalledExactlyOnceWith(buildThreadPath(id));
  archiveBuildThread(owner.scope, id);
  expect(actions().attached).toBe(false);
});

it("opens a task's older workspace as its thread", () => {
  host.workspace.mockReturnValue("/build?thread=sess_1");
  const linked = {
    id: "w1",
    projectId: "alpha",
    name: "cafe",
    taskId: "abc",
    status: "todo" as const,
    lastActivityAt: 1,
  };
  expect(actions([{ ...linked, archived: true }]).attached).toBe(false);
  const action = actions([linked]);
  expect(action.attached).toBe(true);
  action.onClick();
  expect(host.workspace).toHaveBeenCalledExactlyOnceWith(owner.scope, "w1");
  expect(host.open).toHaveBeenCalledExactlyOnceWith("/build?thread=sess_1");
});

it("bounds and sanitizes upstream workspace name seeds without treating names as shell commands", () => {
  expect(slugifyForWorkspaceName("Déjà vu... Test / Łódź")).toBe("deja-vu.-test-lodz");
  expect(slugifyForWorkspaceName("x".repeat(200))).toHaveLength(48);
  expect(slugifyForWorkspaceName("💬")).toBe("");
});

it("starts a worktree thread from an issue or an exact reviewed pull request commit", async () => {
  const start = repositoryWorkspaceActions(owner);
  const source = { teamId: "alpha", checkout: "/shop", number: 31, title: "Café / Intro" };
  const next = async (input: Parameters<typeof start>[0]) => {
    const before = threads().length;
    start(input);
    await vi.waitFor(() => expect(threads()).toHaveLength(before + 1));
    return threads()[0];
  };
  expect(await next({ ...source, type: "issue" })).toMatchObject({
    title: "#31 Café / Intro",
    worktreeMode: "worktree",
    worktreeBranch: "issue-31-cafe-intro",
  });
  const headSha = "a".repeat(40);
  expect(await next({ ...source, type: "pr", headSha })).toMatchObject({
    worktreeBranch: "pr-31-cafe-intro",
    baseBranch: headSha,
  });
  const unsafe = await next({ ...source, type: "pr", headSha: "--upload-pack=foo" });
  expect(unsafe?.baseBranch).toBeUndefined();
  expect(host.place).not.toHaveBeenCalled();
});

it("keeps the Linear or Jira issue with the thread started for it", async () => {
  const trackerRef = "f".repeat(64);
  await startTrackerThread(owner, "ABC-1 Fix it", trackerRef);
  expect(threads()[0]).toMatchObject({ title: "ABC-1 Fix it", trackerRef });
});
