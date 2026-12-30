import { jsonResult, textResult, type NativeDomainHandler } from "@misty/runtime";
import { agentAccountId, type TerminalAgentId } from "@/features/agents";
import { takeFolderPlace } from "./machine/run_place";
import {
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
  type BuildCheckoutMode,
} from "./build_threads";
import {
  getLocalRepositories,
  normalizeRepositoryPath,
  updateLocalRepository,
} from "./repository_registry";
import { admitLocalFolder } from "./RepositoryTreeSection";

/**
 * Window-hosted `build.*` domain handler injected from the desktop shell so `features/`
 * never imports upward from `desktop/`.
 */
export function createBuildDomainHandler(getScope: () => string): NativeDomainHandler {
  const resolveScope = () => getScope() || agentAccountId() || "local";

  return async (action, input, ctx) => {
    const scope = resolveScope();
    const account = agentAccountId();

    if (action === "list_folders") {
      const repos = getLocalRepositories(scope)
        .filter((repo) => !repo.hidden)
        .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name));
      const threads = getBuildThreadsState(scope).threads.filter((t) => !t.archived);
      return jsonResult({
        folders: repos.map((repo) => ({
          id: repo.id,
          name: repo.name,
          path: repo.path,
          isGit: repo.isGit,
          executionHostId: repo.executionHostId,
          pinned: Boolean(repo.pinned),
          threadCount: threads.filter((t) => t.folderId === repo.id).length,
        })),
      });
    }

    if (action === "add_folder") {
      const rawPath = String(input.path ?? "").trim();
      const customName =
        typeof input.name === "string" && input.name.trim() ? input.name.trim() : undefined;
      if (!rawPath) return textResult("Provide the absolute path of a linked folder to add.", true);
      const added = await admitLocalFolder(account, scope, rawPath);
      if (!added) {
        return textResult(
          `Cannot add "${rawPath}" to Build because it is not in a folder linked to Misty yet. Ask the owner to link it first via Build → Add project → Local folder.`,
          true,
        );
      }
      if (customName && customName !== added.name) {
        updateLocalRepository(scope, added.id, { name: customName });
      }
      return jsonResult({
        folder: {
          id: added.id,
          name: customName ?? added.name,
          path: added.path,
          isGit: added.isGit,
          executionHostId: added.executionHostId,
        },
      });
    }

    if (action === "list_threads") {
      const folderId =
        typeof input.folderId === "string" && input.folderId.trim()
          ? input.folderId.trim()
          : undefined;
      const includeArchived = input.includeArchived === true;
      const state = getBuildThreadsState(scope);
      const threads = state.threads
        .filter((t) => (includeArchived || !t.archived) && (!folderId || t.folderId === folderId))
        .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt);
      return jsonResult({
        lastThreadId: state.lastThreadId ?? null,
        threads: threads.map((t) => ({
          id: t.id,
          folderId: t.folderId,
          folderPath: t.folderPath,
          checkoutPath: t.checkoutPath,
          title: t.title,
          worktreeMode: t.worktreeMode,
          ...(t.worktreeBranch ? { worktreeBranch: t.worktreeBranch } : {}),
          ...(t.engine ? { engine: t.engine } : {}),
          started: t.started,
          archived: Boolean(t.archived),
          route: buildThreadPath(t.id),
        })),
      });
    }

    if (action === "create_thread") {
      const rawFolderId =
        typeof input.folderId === "string" && input.folderId.trim()
          ? input.folderId.trim()
          : undefined;
      const rawPath =
        typeof input.path === "string" && input.path.trim() ? input.path.trim() : undefined;
      const repos = getLocalRepositories(scope).filter((r) => !r.hidden);
      let folder = rawFolderId
        ? repos.find((r) => r.id === rawFolderId)
        : rawPath
          ? repos.find((r) => normalizeRepositoryPath(r.path) === normalizeRepositoryPath(rawPath))
          : undefined;
      if (!folder && rawPath) {
        folder = await admitLocalFolder(account, scope, rawPath);
      }
      if (!folder) {
        return textResult(
          rawPath
            ? `Folder "${rawPath}" is not in Build and is not yet linked to Misty. Ask the owner to link it via Build → Add project → Local folder.`
            : "Provide either folderId (from build_list_folders) or path (from projects_list) to create a Build thread.",
          true,
        );
      }
      const requestedMode = String(input.mode ?? "local")
        .trim()
        .toLowerCase();
      const worktreeMode: BuildCheckoutMode =
        requestedMode === "worktree" && folder.isGit ? "worktree" : "local";
      const title =
        typeof input.title === "string" && input.title.trim() ? input.title.trim() : undefined;
      const engine =
        typeof input.engine === "string" && input.engine.trim()
          ? (input.engine.trim() as TerminalAgentId)
          : undefined;
      const created = createBuildThread(scope, {
        folderId: folder.id,
        folderPath: folder.path,
        worktreeMode,
        ...(title ? { title } : {}),
        ...(engine ? { engine } : {}),
      });
      // Without a place of its own, the chat runs where new chats of its folder do.
      if (!input.mode) await takeFolderPlace(scope, created);
      if (folder.folded) updateLocalRepository(scope, folder.id, { folded: false });
      const route = buildThreadPath(created.id);
      const shouldOpen = input.open !== false;
      if (shouldOpen && ctx.app?.navigate) {
        await ctx.app.navigate(route, false);
      }
      return jsonResult({
        thread: {
          id: created.id,
          folderId: created.folderId,
          folderPath: created.folderPath,
          checkoutPath: created.checkoutPath,
          title: created.title,
          worktreeMode: created.worktreeMode,
          ...(created.engine ? { engine: created.engine } : {}),
          route,
        },
        opened: shouldOpen,
      });
    }

    if (action === "open_thread") {
      const threadId = String(input.threadId ?? "").trim();
      if (!threadId) return textResult("Provide threadId (from build_list_threads).", true);
      const thread = getBuildThreadsState(scope).threads.find((t) => t.id === threadId);
      if (!thread) return textResult(`Build thread "${threadId}" was not found.`, true);
      const route = buildThreadPath(thread.id);
      const opened = ctx.app?.navigate
        ? await ctx.app.navigate(route, input.newTab === true)
        : { opened: route };
      return jsonResult({
        threadId: thread.id,
        title: thread.title,
        folderPath: thread.folderPath,
        route,
        navigation: opened,
      });
    }

    return textResult(`Unknown build action "${action}".`, true);
  };
}
