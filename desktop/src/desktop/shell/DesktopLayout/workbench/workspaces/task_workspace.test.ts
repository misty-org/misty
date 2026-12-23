import { expect, it, vi } from "vitest";
import { requestWorkspace, type WorkspaceCatalog } from "./catalog";
import { taskWorkspaceActions, repositoryWorkspaceActions } from "./task_workspace";
import { slugifyForWorkspaceName } from "@misty/work/workspaces/workspace_name";

vi.mock("@/desktop/shell/DesktopLayout/shell_modes", () => ({ localPagePath: () => "" }));
const task = {
  id: "abc",
  projectId: "alpha",
  key: "AL-1",
  title: "AL-1: Closing the Café’s / dashboard",
};
const catalog: WorkspaceCatalog = { groupBy: "none", items: [] };
const linked = {
  id: "w1",
  projectId: "alpha",
  name: "al-1-closing-the-cafes-dashboard",
  taskId: "abc",
  status: "todo" as const,
  lastActivityAt: 1,
};
it("opens a prefilled composer with only the task key, name and project, never auto-starting an agent", () => {
  const handler = vi.fn();
  const off = requestWorkspace.listen(handler);
  try {
    const action = taskWorkspaceActions("scope", catalog)(task);
    expect(action.attached).toBe(false);
    expect(handler).not.toHaveBeenCalled();
    action.onClick();
    expect(handler).toHaveBeenCalledExactlyOnceWith("scope", {
      kind: "new",
      suggestedName: linked.name,
      projectId: "alpha",
      taskId: "abc",
    });
  } finally {
    off();
  }
});
it("resumes an exact project/task pair and leaves archived and unrelated entries untouched", () => {
  const handler = vi.fn();
  const off = requestWorkspace.listen(handler);
  try {
    const active = taskWorkspaceActions("scope", { ...catalog, items: [linked] })(task);
    expect(active.attached).toBe(true);
    active.onClick();
    expect(handler).toHaveBeenCalledWith("scope", {
      kind: "resumeTask",
      id: "w1",
      projectId: "alpha",
      taskId: "abc",
    });
    const next = taskWorkspaceActions("scope", {
      ...catalog,
      items: [
        { ...linked, archived: true },
        { ...linked, id: "w2", projectId: "other" },
      ],
    })(task);
    expect(next.attached).toBe(false);
    next.onClick();
    expect(handler).toHaveBeenLastCalledWith(
      "scope",
      expect.objectContaining({ suggestedName: linked.name + "-2" }),
    );
  } finally {
    off();
  }
});
it("bounds and sanitizes upstream workspace name seeds without treating names as shell commands", () => {
  expect(slugifyForWorkspaceName("Déjà vu... Test / Łódź")).toBe("deja-vu.-test-lodz");
  expect(slugifyForWorkspaceName("x".repeat(200))).toHaveLength(48);
  expect(slugifyForWorkspaceName("💬")).toBe("");
});

it("prefills local worktree setup from an issue or an exact reviewed pull request commit", () => {
  const handler = vi.fn();
  const off = requestWorkspace.listen(handler);
  try {
    const start = repositoryWorkspaceActions("scope", catalog);
    const source = {
      projectId: "project",
      checkout: "/approved",
      number: 31,
      title: "Café / Intro",
    };
    start({ ...source, type: "issue" });
    expect(handler).toHaveBeenCalledWith("scope", {
      kind: "new",
      projectId: "project",
      folder: "/approved",
      isolated: true,
      suggestedName: "issue-31-cafe-intro",
      repositorySource: { branch: "issue-31-cafe-intro", base: undefined },
    });
    const headSha = "a".repeat(40);
    start({ ...source, type: "pr", headSha });
    expect(handler).toHaveBeenCalledWith("scope", {
      kind: "new",
      projectId: "project",
      folder: "/approved",
      isolated: true,
      suggestedName: "pr-31-cafe-intro",
      repositorySource: { branch: "pr-31-cafe-intro", base: headSha },
    });
    start({ ...source, type: "pr", headSha: "--upload-pack=foo" });
    expect(handler.mock.lastCall?.[1].repositorySource.base).toBeUndefined();
  } finally {
    off();
  }
});
