import { threadForkPrepare } from "@api/native/threadFork";
import { agentAccountId, type TerminalAgentId } from "@features/agents";
import { cachedUsageLimits, usageLimits } from "@features/agents/engine-config/usage";
import { savedConversations, uploadSoon } from "@features/agents/sessions";
import { cloneTurnsForFork, sliceTurnsUpToMessage } from "@features/agents/transcript";
import {
  buildThreadPath,
  createBuildThread,
  getBuildThreadsState,
  removeBuildThread,
  updateBuildThread,
} from "@features/build/buildThreads";
import { getLocalRepositories } from "@features/build/repositoryRegistry";
import { getWorkspaceCatalog } from "@features/build/workspaces/catalog";
import { getWorkspaceFolders } from "@features/build/workspaces/workspaceFolder";
import { useWorkspaceStructuredSessionStore } from "@features/build/workspaces/workspaceStructuredSessionStore";
import {
  inspectWorktreeInventory,
  sweepRemoveWorktreeItem,
  type WorktreeItemView,
} from "@features/build/worktreeInventory";
import { threadOf } from "@app/desktop-shell/window-tools/askedChat";
import { dateOf, text, type Input } from "@app/desktop-shell/window-tools/hub/shared";
import type { Here } from "@app/desktop-shell/window-tools/windowTools";

const MOST_OLDER = 200;

function accountNow(): string {
  const account = agentAccountId();
  if (!account) throw new Error("Nobody is signed in to Misty on this computer.");
  return account;
}

async function worktrees(scope: string): Promise<WorktreeItemView[]> {
  const groups = await inspectWorktreeInventory({
    account: accountNow(),
    scope,
    repos: getLocalRepositories(scope),
    buildThreads: getBuildThreadsState(scope).threads,
    workspaces: getWorkspaceCatalog(scope).items,
    workspaceFolders: getWorkspaceFolders(scope),
  });
  return groups.flatMap(({ items }) => items);
}

/** Every turn of a chat that ended, the oldest first. Turns that aren't on screen come from Misty's database. */
async function turnsOf(account: string, id: string) {
  const live = useWorkspaceStructuredSessionStore.getState().sessions[id];
  let runs = [...(live?.runs ?? [])];
  let older = !live || Boolean(live.hasOlder);
  for (let page = 0; older && page < MOST_OLDER; page++) {
    const got = await savedConversations.page(account, id, runs[0]?.run.id);
    if (!got.turns.length) break;
    runs = [...got.turns, ...runs];
    older = got.hasOlder;
  }
  return runs.filter(({ run }) => run.id !== live?.activeRunId);
}

export const buildTools = {
  "usage.get": async (input: Input) => {
    const { providers } = await (input.fresh === true
      ? usageLimits({ refresh: true })
      : cachedUsageLimits());
    return {
      programs: providers.map(({ id, status, plan, windows, fetchedAt }) => ({
        program: id,
        status,
        plan,
        windows,
        asOf: dateOf(fetchedAt),
      })),
    };
  },

  "build.fork_thread": async (input: Input, here: Here) => {
    const account = accountNow();
    const thread = await threadOf(input, here);
    const engine = text(input.engine) || thread.engine || "claude";
    const { atRunId, sourceTurns } = sliceTurnsUpToMessage(await turnsOf(account, thread.id), null);
    const title = text(input.title);
    const created = createBuildThread(here.buildScope, {
      folderId: thread.folderId,
      folderPath: thread.folderPath,
      checkoutPath: thread.checkoutPath,
      worktreeMode: thread.worktreeMode,
      worktreeBranch: thread.worktreeBranch,
      baseBranch: thread.baseBranch,
      title,
      engine: engine as TerminalAgentId,
    });
    try {
      const { mode } = await threadForkPrepare({
        sourceConversationId: thread.id,
        targetConversationId: created.id,
        sourceEngine: thread.engine ?? "claude",
        targetEngine: engine,
        sourceFolder: thread.checkoutPath,
        targetFolder: thread.checkoutPath,
        atRunId,
      });
      updateBuildThread(here.buildScope, created.id, { started: true, customTitle: true, title });
      const copied = cloneTurnsForFork(sourceTurns, created.id, created.id);
      if (copied.length) {
        useWorkspaceStructuredSessionStore.getState().showSaved(created.id, copied);
        await savedConversations.save(
          account,
          {
            id: created.id,
            workspaceId: created.id,
            engineId: engine,
            title,
            folder: thread.checkoutPath,
          },
          copied,
        );
        uploadSoon();
      }
      return {
        threadId: created.id,
        route: buildThreadPath(created.id),
        turns: copied.length,
        ownSession: mode !== "seeded",
      };
    } catch (error) {
      removeBuildThread(here.buildScope, created.id);
      throw error;
    }
  },

  "worktree.leftovers": async (_input: Input, { buildScope }: Here) => ({
    worktrees: (await worktrees(buildScope)).map((item) => ({
      path: item.raw.path,
      project: item.repoPath,
      branch: item.raw.branch,
      status: item.statusLabel,
      why: item.statusReason,
      canGo: item.safeToSweep,
      ...(item.unsafeReasons.length ? { keptBecause: item.unsafeReasons } : {}),
      ...(item.pr ? { pullRequest: { number: item.pr.number, state: item.pr.state } } : {}),
      threads: item.owners.map(({ id, title, active }) => ({ id, title, active })),
      lastActivity: dateOf(item.lastActivityAt),
    })),
  }),

  "worktree.sweep": async (input: Input, { buildScope }: Here) => {
    const account = accountNow();
    const items = await worktrees(buildScope);
    const removed: string[] = [];
    const kept: { path: string; why: string }[] = [];
    for (const path of (input.paths as string[]).map(String)) {
      const item = items.find(({ raw }) => raw.path === path);
      if (!item?.safeToSweep || item.activeRun || item.hasDrafts) {
        const why = item?.unsafeReasons.join(" ") || "worktree_leftovers doesn't say it can go.";
        kept.push({ path, why });
        continue;
      }
      const { threads } = getBuildThreadsState(buildScope);
      const outcome = await sweepRemoveWorktreeItem({
        account,
        scope: buildScope,
        item,
        buildThreads: threads,
      });
      if (outcome.status === "done") removed.push(path);
      else kept.push({ path, why: "reason" in outcome ? outcome.reason : outcome.status });
    }
    return { removed, kept };
  },
};
