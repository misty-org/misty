import { peekSpaceResource, useProjectRepositoryStore } from "@/features/spaces";
import { openTool } from "@/features/agents/tool_host";
import { requestOpenRoute } from "@/shared/lib/open_route";
import type { SpaceProject } from "@misty/work/tasks/project_types";
import { canonicalRepoKey } from "@misty/work/tasks/team_source";
import {
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
  type BuildThread,
  type BuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { cachedFolderRemoteKey } from "@/desktop/shell/DesktopLayout/build-page/linked_projects";
import { takeFolderPlace } from "@/desktop/shell/DesktopLayout/build-page/machine/run_place";
import {
  getLocalRepositories,
  updateLocalRepository,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { admitLocalFolder } from "@/desktop/shell/DesktopLayout/build-page/RepositoryTreeSection";
import { pickWorkspaceDirectory } from "@/desktop/shell/DesktopLayout/build-page/workspaces_helpers";
import { sourceBranch, sourceName } from "@misty/work/workspaces/workspace_name";
import { linkedTrackerWorkspace, type WorkspaceCatalog } from "./catalog";
import { workspaceThread, workspaceThreadPath } from "./workspace_thread";

interface Owner {
  account: string;
  scope: string;
}
type TaskSource = {
  id: string;
  key: string;
  title: string;
  teamId: string;
  projectId?: string;
  spaceId?: string;
};

function checkoutForSpaceProject(
  scope: string,
  spaceId: string | undefined,
  projectId: string | undefined,
): string | undefined {
  if (!spaceId || !projectId) return undefined;
  const repos = getLocalRepositories(scope).filter(
    (repo) => !repo.hidden && repo.executionHostId === "local",
  );
  const manual = repos.find((repo) => repo.linkedSpaceProjects?.[spaceId] === projectId);
  if (manual) return manual.path;
  const projects = peekSpaceResource<SpaceProject[]>(`tasks:projects:${spaceId}`);
  const project = projects?.find((item) => item.id === projectId);
  const targetKey = canonicalRepoKey(project?.repository_url);
  if (!targetKey) return undefined;
  return repos.find(
    (repo) =>
      repo.linkedSpaceProjects?.[spaceId] !== "" && cachedFolderRemoteKey(repo.path) === targetKey,
  )?.path;
}

const titleOf = (key: string, title: string) =>
  title.toLowerCase().startsWith(key.toLowerCase()) ? title : `${key} ${title}`;

/** Opens a new thread in a folder, the way Build starts one. Its agent waits for the first message. */
async function startThread(
  { account, scope }: Owner,
  checkout: string | undefined,
  input: Pick<BuildThread, "title" | "task" | "trackerRef">,
  worktree?: { branch: string; base?: string },
) {
  const folder = checkout
    ? await admitLocalFolder(account, scope, checkout)
    : await pickWorkspaceDirectory(account, scope, () => {});
  if (!folder) return;
  const isolated = folder.isGit ? worktree : undefined;
  const created = createBuildThread(scope, {
    ...input,
    customTitle: true,
    folderId: folder.id,
    folderPath: folder.path,
    worktreeMode: isolated ? "worktree" : "local",
    worktreeBranch: isolated?.branch,
    baseBranch: isolated?.base,
  });
  if (!isolated) void takeFolderPlace(scope, created);
  if (folder.folded) updateLocalRepository(scope, folder.id, { folded: false });
  requestOpenRoute(buildThreadPath(created.id));
}

export function taskWorkspaceActions(
  owner: Owner,
  threads: BuildThreadsState["threads"],
  catalog: WorkspaceCatalog,
) {
  const { scope } = owner;
  const pair = (teamId: string, taskId: string) => JSON.stringify([teamId, taskId]);
  const open = new Map<string, () => string | undefined>();
  const add = (key: string, route: () => string | undefined) => {
    if (!open.has(key)) open.set(key, route);
  };
  for (const { id, archived, task } of threads)
    if (task && !archived) add(pair(task.teamId, task.id), () => buildThreadPath(id));
  for (const { id, archived, taskId, projectId } of catalog.items)
    if (taskId && projectId && !archived)
      add(pair(projectId, taskId), () => workspaceThreadPath(scope, id));
  return (task: TaskSource) => {
    const existing = open.get(pair(task.teamId, task.id));
    return {
      attached: !!existing,
      onClick: () => {
        const route = existing?.();
        if (route) return requestOpenRoute(route);
        const { byProjectId } = useProjectRepositoryStore.getState();
        const checkout =
          checkoutForSpaceProject(scope, task.spaceId, task.projectId) ??
          (Object.hasOwn(byProjectId, task.teamId) ? byProjectId[task.teamId] : undefined);
        void startThread(owner, checkout, {
          title: titleOf(task.key, task.title),
          task: { id: task.id, teamId: task.teamId },
        });
      },
    };
  };
}

// Do not follow an upstream branch, fetch a fork, or switch the working tree.
export function repositoryWorkspaceActions(owner: Owner) {
  return (source: {
    teamId: string;
    checkout: string;
    type: "issue" | "pr";
    number: number;
    title: string;
    headSha?: string;
  }) => {
    if (
      !source.teamId ||
      !source.checkout ||
      !Number.isSafeInteger(source.number) ||
      source.number < 1
    )
      return;
    const base =
      source.type === "pr" &&
      source.headSha &&
      /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(source.headSha)
        ? source.headSha
        : undefined;
    const branch = sourceBranch(
      sourceName({ key: source.type + "-" + source.number, title: source.title }),
    );
    void startThread(
      owner,
      source.checkout,
      { title: titleOf("#" + source.number, source.title) },
      { branch, base },
    );
  };
}

/** The thread a Linear or Jira issue was started in. Read again at click time. */
export function linkedTrackerThread(scope: string, trackerRef: string) {
  const { threads } = getBuildThreadsState(scope);
  return (
    threads.find((thread) => !thread.archived && thread.trackerRef === trackerRef)?.id ??
    linkedTrackerWorkspace(scope, trackerRef)
  );
}

export function openTrackerThread(scope: string, id: string) {
  const thread = workspaceThread(scope, id);
  requestOpenRoute(thread ? buildThreadPath(thread.id) : "/build");
}

/** Starts a Linear or Jira issue's thread in a folder, or asks for one. */
export const startTrackerThread = (
  owner: Owner,
  title: string,
  trackerRef: string,
  checkout?: string,
) => startThread(owner, checkout, { title, trackerRef });

/** Opens what changed in a checkout, and its commits, beside the thread that works in it. */
export async function openCheckoutChanges({ account, scope }: Owner, checkout: string) {
  const { threads, lastThreadId } = getBuildThreadsState(scope);
  const here = threads.filter(
    (thread) => !thread.archived && !thread.remoteOnly && thread.checkoutPath === checkout,
  );
  let thread = here.find(({ id }) => id === lastThreadId) ?? here[0];
  if (!thread) {
    const folder = await admitLocalFolder(account, scope, checkout);
    if (!folder) return;
    thread = createBuildThread(scope, {
      folderId: folder.id,
      folderPath: folder.path,
      worktreeMode: "local",
    });
    void takeFolderPlace(scope, thread);
  }
  openTool("changes");
  requestOpenRoute(buildThreadPath(thread.id));
}
