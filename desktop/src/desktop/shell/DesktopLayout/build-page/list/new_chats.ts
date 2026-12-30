import { useEffect } from "react";
import { newBuildChats, newBuildChatsShown, type NewBuildChat } from "@misty/work/build/chats";
import type { TerminalAgentId } from "@/features/agents";
import { useComposerChoices } from "@/features/agents/composer_controls";
import { followBuild } from "@/native/build";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  ensureChildBuildThread,
  getBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import {
  addLocalRepository,
  getLocalRepositories,
  normalizeRepositoryPath,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";

/** Another profile's window that has the chat's folder takes it first. */
const LET_OTHERS_MS = 3_000;

const folderOf = (scope: string, chat: NewBuildChat) => {
  const path = normalizeRepositoryPath(chat.folder);
  return getLocalRepositories(scope).find((repo) => repo.path === path);
};

function adopt(account: string, scope: string, chat: NewBuildChat): boolean {
  const folder =
    folderOf(scope, chat) ??
    addLocalRepository(scope, { path: chat.folder, isGit: Boolean(chat.branch), spaceId: null });
  if (!folder) return false;
  const worktree = normalizeRepositoryPath(chat.checkout) !== folder.path;
  const parent = chat.parent.trim();
  ensureChildBuildThread(scope, {
    id: chat.id,
    folderId: folder.id,
    folderPath: folder.path,
    checkoutPath: chat.checkout,
    worktreeMode: worktree ? "worktree" : "local",
    worktreeBranch: worktree ? chat.branch || undefined : undefined,
    baseBranch: chat.base_branch || undefined,
    title: chat.title || "New thread",
    customTitle: Boolean(chat.title.trim()),
    engine: (chat.engine || undefined) as TerminalAgentId | undefined,
    parentThreadId: parent || undefined,
    startedBy: parent ? { conversationId: parent } : undefined,
    origin: chat.started_by,
    unopened: true,
  });
  if (chat.model || chat.effort)
    useComposerChoices
      .getState()
      .choose(account, chat.id, { model: chat.model, effort: chat.effort });
  return Boolean(getBuildThread(scope, chat.id));
}

async function takeNew(account: string, scope: string, any: boolean): Promise<boolean> {
  const chats = await newBuildChats();
  const mine = chats.filter(
    (chat) =>
      any ||
      Boolean(folderOf(scope, chat)) ||
      Boolean(chat.parent && getBuildThread(scope, chat.parent)),
  );
  const shown = mine.filter((chat) => adopt(account, scope, chat)).map((chat) => chat.id);
  if (shown.length > 0) await newBuildChatsShown(shown);
  return mine.length < chats.length;
}

/** Puts the chats Misty started by itself in this window's list. They stay on their computer's until a window did. */
export function useNewChats(account: string, scope: string): void {
  useEffect(() => {
    if (!hasTauriInternals() || !account) return;
    let stopped = false;
    let later: ReturnType<typeof setTimeout> | undefined;
    const stops: (() => void)[] = [];
    const take = (any: boolean) => {
      void takeNew(account, scope, any)
        .then((left) => {
          if (stopped || !left) return;
          clearTimeout(later);
          later = setTimeout(() => take(true), LET_OTHERS_MS);
        })
        .catch(() => undefined);
    };
    void followBuild("chats", (event) => {
      if (event.type === "new_chat") take(false);
    })
      .then((stop) => {
        if (stopped) return stop();
        stops.push(stop);
        // Those that came while no window was open.
        take(false);
      })
      .catch(() => undefined);
    return () => {
      stopped = true;
      clearTimeout(later);
      for (const stop of stops) stop();
    };
  }, [account, scope]);
}
