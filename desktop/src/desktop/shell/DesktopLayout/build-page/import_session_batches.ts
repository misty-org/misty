import type { TerminalAgentId } from "@/features/agents";
import {
  importCliSessions,
  parseImportedTurnDocuments,
  projectOf,
  rememberImportFolders,
  type DiscoveredCliSession,
  type ImportSessionItem,
  type ImportedSessionResult,
} from "@/native/session_import";
import { ensureChildBuildThread, updateBuildThread } from "./build_threads";
import {
  addLocalRepository,
  getLocalRepositories,
  normalizeRepositoryPath,
  type LocalRepositoryEntry,
} from "./repository_registry";
import { loadSavedTurns } from "./workspaces/session_saving";
import { useWorkspaceStructuredSessionStore } from "./workspaces/workspace_structured_session_store";
import { failureText } from "./worktrees";

const IMPORT_BATCH_SIZE = 4;

/** Brings the picked chats in a few at a time, each into its folder in Build. */
export async function importSessionBatches({
  accountId,
  importId,
  scope,
  sessions,
  repoByPath,
  allowed,
  targetOf,
  onProgress,
}: {
  accountId: string;
  importId: string;
  scope: string;
  sessions: readonly DiscoveredCliSession[];
  repoByPath: ReadonlyMap<string, LocalRepositoryEntry>;
  /** Folders the person gave access to on the way. */
  allowed: ReadonlySet<string>;
  targetOf(session: DiscoveredCliSession): string;
  onProgress(results: ImportedSessionResult[], done: number): void;
}): Promise<void> {
  const allResults: ImportedSessionResult[] = [];
  /** The project a chat goes into. A worktree's chats go to its repository, unless they were sent somewhere else. */
  const homeOf = (session: DiscoveredCliSession, folder: string) =>
    folder === normalizeRepositoryPath(session.folder)
      ? normalizeRepositoryPath(projectOf(session))
      : folder;
  for (let offset = 0; offset < sessions.length; offset += IMPORT_BATCH_SIZE) {
    const slice = sessions.slice(offset, offset + IMPORT_BATCH_SIZE);
    const items: ImportSessionItem[] = slice.map((session) => {
      const targetFolder = targetOf(session);
      const existingRepo = targetFolder ? repoByPath.get(homeOf(session, targetFolder)) : undefined;
      return {
        engine: session.engine,
        sessionId: session.sessionId,
        relativePath: session.relativePath,
        targetFolder: targetFolder || undefined,
        workspaceId: existingRepo?.id,
        title: session.title,
      };
    });

    try {
      const response = await importCliSessions({
        account: accountId || undefined,
        importId,
        items,
      });
      const added = new Map<string, boolean>();
      for (let idx = 0; idx < response.results.length; idx += 1) {
        const res = response.results[idx]!;
        const source = slice[idx];
        if (res.ok && res.conversationId) {
          const checkoutPath = normalizeRepositoryPath(
            res.folder || (source ? targetOf(source) : ""),
          );
          const folderPath = source ? homeOf(source, checkoutPath) : checkoutPath;
          let repo = folderPath ? repoByPath.get(folderPath) : undefined;
          if (!repo && folderPath) {
            const known = getLocalRepositories(scope).some((item) => item.path === folderPath);
            if (!known) added.set(folderPath, allowed.has(folderPath));
            repo = addLocalRepository(scope, {
              path: folderPath,
              isGit: source?.isGit ?? false,
              spaceId: null,
            });
          }
          if (repo) {
            const engine = res.engine as TerminalAgentId;
            ensureChildBuildThread(scope, {
              id: res.conversationId,
              folderId: repo.id,
              folderPath: repo.path,
              checkoutPath: checkoutPath || repo.path,
              worktreeMode:
                checkoutPath && checkoutPath !== repo.path ? "existing_worktree" : "local",
              title: res.title,
              engine,
            });
            updateBuildThread(
              scope,
              res.conversationId,
              { title: res.title, customTitle: true, engine, started: true },
              true,
            );
          }
          const parsedTurns = parseImportedTurnDocuments(res.turns);
          if (parsedTurns.length > 0) {
            useWorkspaceStructuredSessionStore
              .getState()
              .showSaved(res.conversationId, parsedTurns, {
                hasOlder: res.hasOlder,
                newer: true,
              });
          }
          if (accountId) {
            void loadSavedTurns(accountId, res.conversationId);
          }
        }
        allResults.push(res);
      }
      await rememberImportFolders(
        accountId || undefined,
        importId,
        [...added].map(([path, allowed]) => ({ path, allowed })),
      ).catch(() => undefined);
    } catch (reason) {
      const message = failureText(reason);
      for (const source of slice) {
        allResults.push({
          ok: false,
          engine: source.engine,
          sessionId: source.sessionId,
          title: source.title,
          folder: source.folder,
          turnCount: 0,
          createdAtMs: source.createdAtMs,
          updatedAtMs: source.updatedAtMs,
          alreadyExisted: false,
          resumableNativeSession: false,
          turns: [],
          hasOlder: false,
          error: message,
        });
      }
    }
    onProgress([...allResults], Math.min(offset + slice.length, sessions.length));
  }
}
