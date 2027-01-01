import type { TerminalAgentId } from "@features/agents";
import { seedEngineChoices } from "@features/agents/composerControls";
import { allLayoutViews, useWorkspaceStore } from "@app/windows";
import {
  buildThreadRouteId,
  createBuildThread,
  defaultBuildEngine,
  getBuildThreadsState,
  updateBuildThread,
  type BuildCheckoutMode,
  type BuildThread,
} from "./buildThreads";
import { isEmptyChat } from "./list/listView";
import {
  updateLocalRepository,
  usualCheckout,
  type LocalRepositoryEntry,
} from "./repositoryRegistry";
import { getAccountDrafts } from "./workspaces/useSessionDraft";

/** A chat of this folder that was opened and closed without a word in it, so they don't pile up out of sight. */
function unusedChat(
  account: string,
  scope: string,
  folderId: string,
  mode: BuildCheckoutMode,
): BuildThread | undefined {
  const views = allLayoutViews(useWorkspaceStore.getState().layout);
  const taken = new Set([
    ...views.map((view) => buildThreadRouteId(view.route)),
    ...getAccountDrafts(account).map((draft) => draft.targetId),
  ]);
  return getBuildThreadsState(scope).threads.find(
    (thread) =>
      thread.folderId === folderId &&
      thread.worktreeMode === mode &&
      !thread.archived &&
      isEmptyChat(thread) &&
      !taken.has(thread.id),
  );
}

/**
 * Starts a new Build thread in `repo`, defaulting to the last-used agent, model and effort,
 * unfolding the folder in the sidebar, and giving it a worktree when the folder's new chats get one.
 */
export function startDefaultBuildThread(input: {
  account: string;
  scope: string;
  repo: Pick<LocalRepositoryEntry, "id" | "path" | "isGit" | "folded" | "chatsInWorktree">;
  mode?: BuildCheckoutMode;
  engine?: TerminalAgentId;
}): BuildThread {
  const mode: BuildCheckoutMode = input.repo.isGit
    ? (input.mode ?? usualCheckout(input.repo))
    : "local";
  const engine = input.engine ?? defaultBuildEngine(input.scope);
  const unused = unusedChat(input.account, input.scope, input.repo.id, mode);
  if (unused) updateBuildThread(input.scope, unused.id, { engine });
  const created = unused
    ? { ...unused, engine }
    : createBuildThread(input.scope, {
        folderId: input.repo.id,
        folderPath: input.repo.path,
        worktreeMode: mode,
        engine,
      });
  seedEngineChoices(input.account, created.id, created.engine);
  if (input.repo.folded) updateLocalRepository(input.scope, input.repo.id, { folded: false });
  return created;
}
