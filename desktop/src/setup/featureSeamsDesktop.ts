import "./featureSeamsShared";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistencePort";
import {
  desktopBotsPersistence,
  desktopSessionsPersistence,
} from "@/features/sessions/desktopPersistence";
import { clearRequestTraces, followRequestTraces } from "@/api/client/requestTraces";
import { useUserStore } from "@/features/account/core";
import { provideBuildHere } from "@/native/build";
import {
  accountResets,
  deviceDataErasers,
  hostTransportPort,
  openSignOutSheet,
  relayHostTransport,
} from "@/features/account";
import { MistyMarkdown } from "@/features/agents";
import { repositoryForgeAPI, skillsAndProjectAPI } from "@/features/agents/projectRepository";
import { signOutSheetPort } from "@/features/account/accountSeams";
import { lazyTool } from "@misty-ui/desktop";
import { pageExportPort, pageNativeRoutesPort } from "@/features/spaces/pageSetup";
import { engineConfigHost } from "@/features/engine-config/host";
import {
  dockLeaves,
  spacesDirectory,
  switchSpaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceStore,
  useWorkspaceViewTitle,
} from "@/features/app-windows";
import { loadLinkPreview } from "@/features/file-access";
import { linkPreviewPort } from "@/shared/lib/linkPreviewPort";
import { workspaceViewTitlePort } from "@/shared/lib/workspaceTitlePort";
import { shellNavigationPort } from "@/shell/shellNavigationPort";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { elsewherePort } from "@/shared/platform/nativeInvoke";
import { liveAgentsPort } from "@/shared/lib/liveAgentsPort";
import {
  listLiveAgents,
  liveAgentRoute,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/liveAgents";
import { workDraftPort } from "@/shared/lib/workDraftPort";
import { commentDraftPort } from "@/shared/lib/commentDraftPort";
import { threadFoldersPort } from "@/shared/lib/threadFoldersPort";
import {
  getBuildThread,
  getBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { requestBuildFoldersEdit } from "@/desktop/shell/DesktopLayout/build-page/worktreePrefs";
import { useBotsStore } from "@/features/sessions";
import { appendSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import { agentControlPort } from "@/shared/lib/agentControlPort";
import * as desktopAgentControl from "@/native/agentControl";
import {
  appendWorkDraft,
  openWorkDraft,
  workDraftRoute,
  workDraftTargets,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workDraft";
import { useFocusedRoute } from "@/desktop/shell/DesktopLayout/navbar/SpaceNavigator";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcutTypes";
import { allBrowsingData, clearBrowsingData, personStore } from "@/features/browser";
import { screenAudioPort } from "@/features/voice";
import { botSchedulePort } from "@/shared/lib/botSchedulePort";
import {
  projectRepositoryPort,
  followProjectCheckouts,
  blankOfficeFilesPort,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";

liveAgentsPort.provide({ list: listLiveAgents, route: liveAgentRoute });
provideBuildHere();
botSchedulePort.provide({
  create: async (input) =>
    (
      await import("@/desktop/shell/DesktopLayout/workflows/workflowFiles")
    ).createScheduledBotWorkflow(input),
});
threadFoldersPort.provide({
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
shellNavigationPort.provide({
  switchSpace: switchSpaceWindow,
  useFocusedRoute,
  useActiveSpace: useWindowSpace,
});
workspaceViewTitlePort.provide(useWorkspaceViewTitle);
linkPreviewPort.provide(loadLinkPreview);
projectRepositoryPort.provide({
  Views: lazyTool(async () => ({
    default: (await import("@/features/spaces/code-review/ProjectRepositoryViews"))
      .ProjectRepositoryViews,
  })),
  Inbox: lazyTool(async () => ({
    default: (await import("@/features/spaces/tasks/trackers/TrackerInbox")).WorkbenchTrackerInbox,
  })),
  remoteInfo: repositoryForgeAPI.remoteInfo,
  clone: repositoryForgeAPI.clone,
  readMistyJson: skillsAndProjectAPI.readMistyJson,
  runMistyJsonScript: skillsAndProjectAPI.runMistyJsonScript,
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
  const { runElsewhere } = await import("@/features/remote-projects/remoteProjectCommands");
  return runElsewhere(command, args, folder);
};
signOutSheetPort.provide(openSignOutSheet);
screenAudioPort.provide(async (room, onStopped) => {
  const { shareScreenAudio } = await import("@/features/voice/calls/screenAudio");
  return shareScreenAudio(room, onStopped);
});
pageNativeRoutesPort.provide(async () => [
  (await import("@/features/spaces/page/pageApiImport")).handleImport,
]);
pageExportPort.provide(async (...args) =>
  (await import("@/features/spaces/page/pageExport")).exportPageAs(...args),
);
blankOfficeFilesPort.provide({
  createBlankDocxBytes: () =>
    import("@/features/spaces/docs/docsNative").then((m) => m.createBlankDocxBytes()),
  createBlankXlsxBytes: () =>
    import("@/features/spaces/sheets/sheetsNative").then((m) => m.createBlankXlsxBytes()),
  createBlankPptxBytes: () =>
    import("@/features/spaces/slides/slidesNative").then((m) => m.createBlankPptxBytes()),
});

accountResets.listen(clearRequestTraces);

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

engineConfigHost.provide({
  Markdown: MistyMarkdown,
});

hostTransportPort.provide(relayHostTransport);
agentControlPort.provide(desktopAgentControl);
sessionsPersistencePort.provide(desktopSessionsPersistence);
botsPersistencePort.provide(desktopBotsPersistence);
