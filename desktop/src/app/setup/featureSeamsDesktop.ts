import { clearRequestTraces, followRequestTraces } from "@api/client/requestTraces";
import { useUserStore } from "@features/account/core";
import { provideBuildHere } from "@api/native/build";
import {
  accountResets,
  deviceDataErasers,
} from "@features/account";
import {
  dockLeaves,
  spacesDirectory,
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceStore,
} from "@app/windows";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { elsewherePort } from "@shared/platform/nativeInvoke";
import { liveAgentsPort } from "@shared/lib/liveAgentsPort";
import { listLiveAgents, liveAgentRoute } from "@features/build/workspaces/liveAgents";
import { workDraftPort } from "@shared/lib/workDraftPort";
import { commentDraftPort } from "@shared/lib/commentDraftPort";
import { threadFoldersPort } from "@shared/lib/threadFoldersPort";
import { getBuildThread, getBuildThreadsState } from "@features/build/buildThreads";
import { requestBuildFoldersEdit } from "@features/build/worktreePrefs";
import { useBotsStore } from "@features/agents/sessions";
import { appendSessionDraft } from "@features/build/workspaces/useSessionDraft";
import {
  appendWorkDraft,
  openWorkDraft,
  workDraftRoute,
  workDraftTargets,
} from "@features/build/workspaces/workDraft";
import { shortcutScope } from "@features/settings/shortcuts";
import type { ShortcutScope } from "@shared/shortcuts/shortcutTypes";
import { allBrowsingData, clearBrowsingData, personStore } from "@features/browser";
import {
  endCallsForAccountReset,
  previewSound,
  useActiveVoiceChannel,
  useCallSpeaking,
} from "@features/spaces/voice";
import { soundPreviewPort } from "@features/settings/soundPreviews";
import { botSchedulePort } from "@shared/lib/botSchedulePort";
import {
  followProjectCheckouts,
  resetSpacesAccountState,
  voiceActivity,
  useSpacesStore,
} from "@features/spaces";

liveAgentsPort.provide({ list: listLiveAgents, route: liveAgentRoute });
provideBuildHere();
botSchedulePort.provide({
  create: async (input) =>
    (await import("@features/automations/workflowFiles")).createScheduledBotWorkflow(input),
});
threadFoldersPort.provide({
  threads() {
    const scope = useUserStore.getState().me?.id || useUserStore.getState().accountId || "local";
    return getBuildThreadsState(scope)
      .threads.filter((thread) => !thread.archived)
      .sort((a, b) => b.updatedAt - a.updatedAt)
      .map(({ id, title, folderPath }) => ({ id, title, folderPath }));
  },
  getPrimaryFolder(conversationId) {
    const scope = useUserStore.getState().me?.id || useUserStore.getState().accountId || "local";
    const thread = getBuildThread(scope, conversationId);
    return thread?.checkoutPath || thread?.folderPath;
  },
  getExtraFolders(conversationId) {
    const scope = useUserStore.getState().me?.id || useUserStore.getState().accountId || "local";
    const thread = getBuildThread(scope, conversationId);
    return thread?.extraFolders ?? [];
  },
  openManageFolders(conversationId) {
    requestBuildFoldersEdit.run(conversationId);
  },
  findOwnerForBranch(repoPath, branch) {
    const scope = useUserStore.getState().me?.id || useUserStore.getState().accountId || "local";
    const cleanBranch = branch.replace(/^refs\/heads\//, "").trim();
    if (!cleanBranch) return undefined;
    const threads = getBuildThreadsState(scope).threads;
    const match = threads.find((t) => {
      if (t.archived) return false;
      if (
        (t.folderPath === repoPath || t.checkoutPath === repoPath) &&
        t.worktreeBranch?.replace(/^refs\/heads\//, "") === cleanBranch
      ) {
        return true;
      }
      return (t.extraFolders ?? []).some(
        (extra) =>
          (extra.folderPath === repoPath || extra.checkoutPath === repoPath) &&
          extra.worktreeBranch?.replace(/^refs\/heads\//, "") === cleanBranch,
      );
    });
    return match ? { threadId: match.id, title: match.title, engine: match.engine } : undefined;
  },
});
workDraftPort.provide({
  targets: workDraftTargets,
  open: openWorkDraft,
  append: appendWorkDraft,
  route: workDraftRoute,
});
commentDraftPort.provide({
  targets() {
    const workTargets = workDraftTargets().map((item) => ({
      id: item.id,
      name: item.name,
      kind: item.kind === "new-thread" ? ("new-thread" as const) : ("thread" as const),
      detail: item.branch ?? item.folderPath,
      folderPath: item.folderPath,
      branch: item.branch,
    }));
    const bots = Object.values(useBotsStore.getState().botsById).map((bot) => ({
      id: `bot:${bot.botId}`,
      name: bot.name || "Bot",
      kind: "bot" as const,
      detail: bot.card.job || bot.instructions || "Bot chat",
    }));
    return [...workTargets, ...bots];
  },
  insertDraft(targetId, text, options) {
    const scope = useUserStore.getState().me?.id || useUserStore.getState().accountId || "local";
    if (targetId.startsWith("bot:")) {
      const botId = targetId.slice(4);
      const bot = useBotsStore.getState().botsById[botId];
      const chatKey = bot?.sessionId || botId;
      appendSessionDraft(scope, "bot", chatKey, text);
      const params = new URLSearchParams({ bot: botId });
      if (bot?.sessionId) params.set("chat", bot.sessionId);
      const route = `/bots?${params.toString()}`;
      if (options?.navigate !== false) requestOpenRoute(route);
      return { targetId, targetName: bot?.name || "Bot", route };
    }
    const resolvedId =
      options?.navigate !== false ? openWorkDraft(targetId, text) : appendWorkDraft(targetId, text);
    const route = workDraftRoute(resolvedId);
    return { targetId: resolvedId, route };
  },
});
const desktopScope = () => {
  const { me, accountId } = useUserStore.getState();
  return {
    account: me?.id || accountId,
    profile: useProfileWindowStore.getState().profile.id,
    spaceId: useSpaceWindowStore.getState().identity.spaceId,
  };
};
const diagnostics = followRequestTraces(desktopScope);
const checkouts = followProjectCheckouts(desktopScope);
const unsubscribeScopes = [
  useUserStore.subscribe(diagnostics.sync),
  useProfileWindowStore.subscribe(diagnostics.sync),
  useSpaceWindowStore.subscribe(diagnostics.sync),
  useUserStore.subscribe(checkouts.sync),
  useProfileWindowStore.subscribe(checkouts.sync),
  useSpaceWindowStore.subscribe(checkouts.sync),
];
if (import.meta.hot)
  import.meta.hot.dispose(() => {
    for (const unsubscribe of unsubscribeScopes) unsubscribe();
    diagnostics.stop();
    checkouts.stop();
  });
elsewherePort.call = async (command, args, folder) => {
  const { runElsewhere } = await import("@features/agents/remote-projects/remoteProjectCommands");
  return runElsewhere(command, args, folder);
};
accountResets.listen(() => {
  endCallsForAccountReset();
  resetSpacesAccountState();
  clearRequestTraces();
});

deviceDataErasers.listen(async () => {
  if (personStore()) await clearBrowsingData(allBrowsingData);
});

spacesDirectory.provide(useSpacesStore);

function focusedShortcutScope(): ShortcutScope {
  const { layout } = useWorkspaceStore.getState();
  const pane = dockLeaves(layout.root).find((candidate) => candidate.id === layout.focusedPaneId);
  const tab = pane?.views.find((candidate) => candidate.id === pane.activeViewId);
  switch (tab?.surfaceId) {
    case "space":
      return "tool:space";
    default:
      return "workspace";
  }
}

shortcutScope.provide(focusedShortcutScope);

soundPreviewPort.provide(previewSound);
voiceActivity.provide({ useActiveVoiceChannel, useCallSpeaking });
