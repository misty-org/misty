import { beforeEach, expect, it } from "vitest";
import { useServerConversations } from "@/features/sessions";
import {
  createBuildThread,
  getBuildThread,
  getBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { getLocalRepositories } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { createLocalWorkspace } from "./catalog";
import { bindWorkspaceFolder } from "./workspace_folder";
import { workspaceThread } from "./workspace_thread";

let scope: string;
const make = (folder?: string) => {
  const id = createLocalWorkspace(scope, { name: "Fix the till", status: "todo" });
  if (folder) bindWorkspaceFolder(scope, id, folder);
  return id;
};
const conversation = (id: string, workspace: string, updated: string) => ({
  id,
  workspace_id: workspace,
  engine_id: "codex",
  title: id,
  updated_at: updated,
});

beforeEach(() => {
  scope = JSON.stringify(["me", crypto.randomUUID(), "w", "global"]);
  useServerConversations.setState({ byId: {} });
});

it("goes on with a workspace's chat as a thread of the folder its worktree was made from", () => {
  const id = make("/shop/.worktrees/till");
  const thread = workspaceThread(scope, id, { id: "sess_1", title: "Till", engine: "claude" });
  const [folder] = getLocalRepositories(scope);
  expect(folder?.path).toBe("/shop");
  expect(thread).toMatchObject({
    id: "sess_1",
    folderId: folder?.id,
    checkoutPath: "/shop/.worktrees/till",
    worktreeMode: "worktree",
    title: "Till",
    engine: "claude",
    started: true,
  });
  expect(workspaceThread(scope, id, { id: "sess_1" })?.id).toBe("sess_1");
  expect(getBuildThreadsState(scope).threads).toHaveLength(1);
});

it("opens the newest chat, or an empty thread there when it has none", () => {
  const id = make("/shop");
  useServerConversations.setState({
    byId: {
      sess_old: conversation("sess_old", id, "2026-12-01T00:00:00Z"),
      sess_new: conversation("sess_new", id, "2026-12-02T00:00:00Z"),
    } as never,
  });
  expect(workspaceThread(scope, id)?.id).toBe("sess_new");
  const empty = workspaceThread(scope, make("/bakery"));
  expect(empty).toMatchObject({ checkoutPath: "/bakery", title: "Fix the till", started: false });
});

it("puts an agent's chat under the thread that started it", () => {
  const parent = createBuildThread(scope, { folderId: "repo-shop", folderPath: "/shop" });
  workspaceThread(scope, parent.id, { id: "sess_child" });
  expect(getBuildThread(scope, "sess_child")?.parentThreadId).toBe(parent.id);
  expect(workspaceThread(scope, parent.id)?.id).toBe(parent.id);
});

it("has none without a folder on this computer", () => {
  expect(workspaceThread(scope, make(), { id: "sess_1" })).toBeUndefined();
});
