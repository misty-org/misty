import { agentAccountId, type TerminalAgentId } from "@features/agents";
import { buildThreadPath, createBuildThread, getBuildThreadsState } from "./buildThreads";
import {
  getLocalRepositories,
  normalizeRepositoryPath,
  updateLocalRepository,
  usualCheckout,
  type LocalRepositoryEntry,
} from "./repositoryRegistry";
import { admitLocalFolder } from "./RepositoryTreeSection";

type Input = Record<string, unknown>;
interface Here {
  buildScope: string;
  open(route: string, newTab: boolean): unknown;
}

const text = (value: unknown) => (typeof value === "string" && value.trim()) || undefined;
const scopeOf = ({ buildScope }: Here) => buildScope || agentAccountId() || "local";
const shownFolders = (scope: string) => getLocalRepositories(scope).filter((repo) => !repo.hidden);

const describeFolder = ({ id, name, path, isGit, executionHostId }: LocalRepositoryEntry) => ({
  id,
  name,
  path,
  isGit,
  executionHostId,
});

/** What agents can do in Build: its folders and threads. The schemas are in the background program's catalog. */
export const buildTools = {
  listFolders(_input: Input, here: Here) {
    const scope = scopeOf(here);
    const threads = getBuildThreadsState(scope).threads.filter((thread) => !thread.archived);
    const folders = shownFolders(scope)
      .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name))
      .map((repo) => ({
        ...describeFolder(repo),
        pinned: Boolean(repo.pinned),
        threadCount: threads.filter((thread) => thread.folderId === repo.id).length,
      }));
    return { folders };
  },

  async addFolder(input: Input, here: Here) {
    const scope = scopeOf(here);
    const path = text(input.path);
    if (!path) throw new Error("Provide the absolute path of a linked folder to add.");
    const added = await admitLocalFolder(agentAccountId(), scope, path);
    if (!added)
      throw new Error(
        `Cannot add "${path}" to Build because it is not in a folder linked to Misty yet. Ask the owner to link it first via Build → Add project → Local folder.`,
      );
    const name = text(input.name) ?? added.name;
    if (name !== added.name) updateLocalRepository(scope, added.id, { name });
    return { folder: { ...describeFolder(added), name } };
  },

  listThreads(input: Input, here: Here) {
    const folderId = text(input.folderId);
    const { threads, lastThreadId } = getBuildThreadsState(scopeOf(here));
    return {
      lastThreadId: lastThreadId ?? null,
      threads: threads
        .filter(
          (thread) =>
            (input.includeArchived === true || !thread.archived) &&
            (!folderId || thread.folderId === folderId),
        )
        .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt)
        .map((thread) => ({
          id: thread.id,
          folderId: thread.folderId,
          folderPath: thread.folderPath,
          checkoutPath: thread.checkoutPath,
          title: thread.title,
          worktreeMode: thread.worktreeMode,
          ...(thread.worktreeBranch ? { worktreeBranch: thread.worktreeBranch } : {}),
          ...(thread.engine ? { engine: thread.engine } : {}),
          started: thread.started,
          archived: Boolean(thread.archived),
          route: buildThreadPath(thread.id),
        })),
    };
  },

  async createThread(input: Input, here: Here) {
    const scope = scopeOf(here);
    const folderId = text(input.folderId);
    const path = text(input.path);
    const known = shownFolders(scope).find((repo) =>
      folderId
        ? repo.id === folderId
        : path && normalizeRepositoryPath(repo.path) === normalizeRepositoryPath(path),
    );
    const folder = known ?? (path && (await admitLocalFolder(agentAccountId(), scope, path)));
    if (!folder)
      throw new Error(
        path
          ? `Folder "${path}" is not in Build and is not yet linked to Misty. Ask the owner to link it via Build → Add project → Local folder.`
          : "Provide either folderId (from build_list_folders) or path (from projects_list) to create a Build thread.",
      );
    const title = text(input.title);
    const engine = text(input.engine) as TerminalAgentId | undefined;
    const thread = createBuildThread(scope, {
      folderId: folder.id,
      folderPath: folder.path,
      worktreeMode: !input.mode
        ? usualCheckout(folder)
        : input.mode === "worktree" && folder.isGit
          ? "worktree"
          : "local",
      ...(title ? { title } : {}),
      ...(engine ? { engine } : {}),
    });
    if (folder.folded) updateLocalRepository(scope, folder.id, { folded: false });
    const route = buildThreadPath(thread.id);
    const opened = input.open !== false;
    if (opened) here.open(route, false);
    return {
      thread: {
        id: thread.id,
        folderId: thread.folderId,
        folderPath: thread.folderPath,
        checkoutPath: thread.checkoutPath,
        title: thread.title,
        worktreeMode: thread.worktreeMode,
        ...(thread.engine ? { engine: thread.engine } : {}),
        route,
      },
      opened,
    };
  },

  openThread(input: Input, here: Here) {
    const threadId = text(input.threadId);
    const thread = getBuildThreadsState(scopeOf(here)).threads.find(({ id }) => id === threadId);
    if (!thread) throw new Error(`Build thread "${threadId}" was not found.`);
    const route = buildThreadPath(thread.id);
    return {
      threadId: thread.id,
      title: thread.title,
      folderPath: thread.folderPath,
      route,
      navigation: here.open(route, input.newTab === true),
    };
  },
};
