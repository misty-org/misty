import { useEffect } from "react";
import { notify } from "@misty-ui/desktop";
import { handedSessions, handedSessionsTaken, type HandedSession } from "@misty/work/build/chats";
import type { TerminalAgentId } from "@/features/agents";
import { followBuild } from "@/native/build";
import {
  importCliSessions,
  parseImportedTurnDocuments,
  rememberImportFolders,
} from "@/native/sessionImport";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  buildThreadPath,
  ensureChildBuildThread,
  getBuildThread,
  updateBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import {
  addLocalRepository,
  getLocalRepositories,
  normalizeRepositoryPath,
} from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { loadSavedTurns } from "@/desktop/shell/DesktopLayout/build-page/workspaces/sessionSaving";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceStructuredSessionStore";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";

const underWay = new Set<string>();

/** Brings one in as an import of its own, so it can be undone like one. */
async function bringIn(account: string, scope: string, session: HandedSession): Promise<void> {
  const importId = crypto.randomUUID();
  const { results } = await importCliSessions({
    account,
    importId,
    items: [
      {
        engine: session.engine,
        sessionId: session.session,
        relativePath: session.path,
        targetFolder: session.folder,
        title: session.title || undefined,
      },
    ],
  });
  const result = results[0];
  if (!result?.ok || !result.conversationId) {
    throw new Error(result?.error ?? "The session couldn't be read.");
  }
  const id = result.conversationId;
  const path = normalizeRepositoryPath(result.folder || session.folder);
  // A worktree Misty made belongs to the folder it was made from.
  const main = path.replace(/[\\/]\.worktrees[\\/][^\\/]+$/, "");
  const known = getLocalRepositories(scope).find((item) => item.path === main);
  const folder = known ?? addLocalRepository(scope, { path: main, spaceId: null });
  if (!folder) throw new Error("Its folder couldn't be added to Build.");
  if (!known) await rememberImportFolders(account, importId, [{ path: main, allowed: false }]);
  if (!getBuildThread(scope, id)) {
    ensureChildBuildThread(scope, {
      id,
      folderId: folder.id,
      folderPath: folder.path,
      checkoutPath: path,
      worktreeMode: path === main ? "local" : "worktree",
      title: result.title,
      engine: result.engine as TerminalAgentId,
    });
    updateBuildThread(scope, id, { started: true }, true);
  }
  const turns = parseImportedTurnDocuments(result.turns);
  if (turns.length) {
    useWorkspaceStructuredSessionStore
      .getState()
      .showSaved(id, turns, { hasOlder: result.hasOlder, newer: true });
  }
  void loadSavedTurns(account, id);
  notify({
    message: `${result.title} was handed over from your terminal.`,
    action: { label: "Open", onSelect: () => requestOpenRoute(buildThreadPath(id)) },
  });
}

async function takeHanded(account: string, scope: string): Promise<void> {
  for (const session of await handedSessions()) {
    if (underWay.has(session.id)) continue;
    underWay.add(session.id);
    try {
      await bringIn(account, scope, session);
    } catch (reason) {
      notify({
        tone: "error",
        message: `A session from your terminal couldn't be brought in. ${failureText(reason)}`,
      });
    }
    // One that can't be brought in isn't tried again and again. The owner can hand it over once more.
    await handedSessionsTaken([session.id]).catch(() => undefined);
    underWay.delete(session.id);
  }
}

/** Brings in the sessions the owner handed over from their terminal, also those from when no window was open. */
export function useHandedSessions(account: string, scope: string): void {
  useEffect(() => {
    if (!hasTauriInternals() || !account) return;
    let stopped = false;
    let stop: (() => void) | undefined;
    const take = () => void takeHanded(account, scope).catch(() => undefined);
    void followBuild("chats", (event) => {
      if (event.type === "handed_over") take();
    })
      .then((end) => {
        if (stopped) return end();
        stop = end;
        take();
      })
      .catch(() => undefined);
    return () => {
      stopped = true;
      stop?.();
    };
  }, [account, scope]);
}
