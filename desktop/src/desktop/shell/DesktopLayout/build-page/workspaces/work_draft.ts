import { readAPIAccountId } from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/run_events";
import { useProjectRepositoryStore } from "@/features/spaces";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import {
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import {
  addLocalRepository,
  getLocalRepositories,
  normalizeRepositoryPath,
  repositoryNameFromPath,
  updateLocalRepository,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { takeFolderPlace } from "@/desktop/shell/DesktopLayout/build-page/machine/run_place";
import { appendSessionDraft } from "./use_session_draft";

const THREAD_TARGET_PREFIX = "build-thread:";
const NEW_THREAD_REPO_PREFIX = "new-build-thread:repo:";
const NEW_THREAD_PATH_PREFIX = "new-build-thread:path:";

export interface WorkDraftTarget {
  id: string;
  name: string;
  kind?: "thread" | "new-thread";
  folderPath?: string;
  checkoutPath?: string;
  branch?: string;
}

function currentAccountId() {
  return readAPIAccountId() || agentAccountId();
}

export function currentWorkScope() {
  return globalScopeKey(currentAccountId(), currentProfile().id, currentWindowId());
}

function ownedLinkedCheckouts(): string[] {
  const account = currentAccountId();
  const profile = currentProfile().id;
  const spaceId = spaceWindow().spaceId;
  if (!account || !spaceId) return [];
  const store = useProjectRepositoryStore.getState();
  if (!store.owns(account, spaceId, profile)) return [];
  const seen = new Set<string>();
  const paths: string[] = [];
  for (const raw of Object.values(store.byProjectId)) {
    const normalized = normalizeRepositoryPath(raw);
    if (!normalized || seen.has(normalized)) continue;
    seen.add(normalized);
    paths.push(normalized);
  }
  return paths;
}

function formatThreadTargetName(thread: BuildThread, folderName: string): string {
  const suffix = thread.worktreeBranch ? `${folderName}, ${thread.worktreeBranch}` : folderName;
  return `${thread.title} (${suffix})`;
}

function writeBuildThreadDraft(
  scope: string,
  thread: BuildThread,
  text: string,
  navigate: boolean,
): string {
  appendSessionDraft(scope, thread.id, thread.id, text);
  if (navigate) requestOpenRoute(buildThreadPath(thread.id));
  return `${THREAD_TARGET_PREFIX}${thread.id}`;
}

export function isNewBuildThreadTarget(id: string): boolean {
  return id.startsWith(NEW_THREAD_REPO_PREFIX) || id.startsWith(NEW_THREAD_PATH_PREFIX);
}

export function workDraftRoute(id: string): string | undefined {
  const scope = currentWorkScope();
  const buildState = getBuildThreadsState(scope);
  if (id.startsWith(THREAD_TARGET_PREFIX)) {
    const threadId = id.slice(THREAD_TARGET_PREFIX.length);
    const thread = buildState.threads.find((item) => !item.archived && item.id === threadId);
    return thread ? buildThreadPath(thread.id) : undefined;
  }
  const directThread = buildState.threads.find((item) => !item.archived && item.id === id);
  return directThread ? buildThreadPath(directThread.id) : undefined;
}

export function workDraftTargets(): WorkDraftTarget[] {
  const scope = currentWorkScope();
  const targets: WorkDraftTarget[] = [];

  const repos = getLocalRepositories(scope).filter((repo) => !repo.hidden);
  const repoById = new Map(repos.map((repo) => [repo.id, repo]));
  const repoPaths = new Set(repos.map((repo) => normalizeRepositoryPath(repo.path)));

  // 1. Active Build threads (newest updated first).
  const threads = getBuildThreadsState(scope)
    .threads.filter((thread) => !thread.archived)
    .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt);
  for (const thread of threads) {
    const folderName =
      repoById.get(thread.folderId)?.name ?? repositoryNameFromPath(thread.folderPath);
    targets.push({
      id: `${THREAD_TARGET_PREFIX}${thread.id}`,
      name: formatThreadTargetName(thread, folderName),
      kind: "thread",
      folderPath: normalizeRepositoryPath(thread.folderPath),
      checkoutPath: normalizeRepositoryPath(thread.checkoutPath),
      ...(thread.worktreeBranch ? { branch: thread.worktreeBranch } : {}),
    });
  }

  // 2. Option to start a new Build thread in each Build folder.
  for (const repo of repos) {
    const normalized = normalizeRepositoryPath(repo.path);
    targets.push({
      id: `${NEW_THREAD_REPO_PREFIX}${repo.id}`,
      name: `New thread in ${repo.name}`,
      kind: "new-thread",
      folderPath: normalized,
      checkoutPath: normalized,
    });
  }

  // 3. Option to start a new Build thread in any owned linked Space checkout not yet in Build.
  for (const path of ownedLinkedCheckouts()) {
    if (repoPaths.has(path)) continue;
    targets.push({
      id: `${NEW_THREAD_PATH_PREFIX}${path}`,
      name: `New thread in ${repositoryNameFromPath(path)}`,
      kind: "new-thread",
      folderPath: path,
      checkoutPath: path,
    });
  }

  return targets;
}

function writeWorkDraft(id: string, text: string, navigate: boolean): string {
  const scope = currentWorkScope();
  const buildState = getBuildThreadsState(scope);

  if (id.startsWith(THREAD_TARGET_PREFIX)) {
    const threadId = id.slice(THREAD_TARGET_PREFIX.length);
    const thread = buildState.threads.find((item) => !item.archived && item.id === threadId);
    if (!thread) throw Error("This thread is no longer open. Choose another one.");
    return writeBuildThreadDraft(scope, thread, text, navigate);
  }

  if (id.startsWith(NEW_THREAD_REPO_PREFIX)) {
    const repoId = id.slice(NEW_THREAD_REPO_PREFIX.length);
    const repo = getLocalRepositories(scope).find((item) => !item.hidden && item.id === repoId);
    if (!repo) throw Error("This folder is no longer available. Choose another one.");
    const created = createBuildThread(scope, {
      folderId: repo.id,
      folderPath: repo.path,
      worktreeMode: "local",
      engine: buildState.lastEngine,
    });
    void takeFolderPlace(scope, created);
    if (repo.folded) updateLocalRepository(scope, repo.id, { folded: false });
    return writeBuildThreadDraft(scope, created, text, navigate);
  }

  if (id.startsWith(NEW_THREAD_PATH_PREFIX)) {
    const path = normalizeRepositoryPath(id.slice(NEW_THREAD_PATH_PREFIX.length));
    if (!path || !ownedLinkedCheckouts().includes(path)) {
      throw Error("This checkout is no longer linked. Choose another destination.");
    }
    const repo = addLocalRepository(scope, { path, isGit: true });
    if (!repo) {
      throw Error("Couldn’t open a thread for this folder. Choose another destination.");
    }
    const created = createBuildThread(scope, {
      folderId: repo.id,
      folderPath: repo.path,
      worktreeMode: "local",
      engine: buildState.lastEngine,
    });
    void takeFolderPlace(scope, created);
    if (repo.folded) updateLocalRepository(scope, repo.id, { folded: false });
    return writeBuildThreadDraft(scope, created, text, navigate);
  }

  // Also accept a raw active Build thread ID directly.
  const directThread = buildState.threads.find((item) => !item.archived && item.id === id);
  if (!directThread) throw Error("This thread is no longer open. Choose another one.");
  return writeBuildThreadDraft(scope, directThread, text, navigate);
}

export function openWorkDraft(id: string, text: string): string {
  return writeWorkDraft(id, text, true);
}

/** Appends text to the target Build thread's draft without navigating away. */
export function appendWorkDraft(id: string, text: string): string {
  return writeWorkDraft(id, text, false);
}
