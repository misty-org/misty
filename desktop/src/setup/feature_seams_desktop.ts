import "./feature_seams_shared";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistence_port";
import {
  desktopBotsPersistence,
  desktopSessionsPersistence,
} from "@/features/sessions/desktop_persistence";
import { clearRequestTraces, followRequestTraces } from "@/api/client/request_traces";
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
import { repositoryForgeAPI, skillsAndProjectAPI } from "@/features/agents/project_repository";
import { signOutSheetPort } from "@/features/account/account_seams";
import { lazyTool } from "@misty/ui";
import { pageExportPort, pageNativeRoutesPort } from "@/features/spaces/page_setup";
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
import { linkPreviewPort } from "@/shared/lib/link_preview_port";
import { workspaceViewTitlePort } from "@/shared/lib/workspace_title_port";
import { shellNavigationPort } from "@/shell/shell_navigation_port";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { elsewherePort } from "@/shared/platform/native_invoke";
import { liveAgentsPort } from "@/shared/lib/live_agents_port";
import {
  listLiveAgents,
  liveAgentRoute,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/live_agents";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import { commentDraftPort } from "@/shared/lib/comment_draft_port";
import { threadFoldersPort } from "@/shared/lib/thread_folders_port";
import {
  getBuildThread,
  getBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { requestBuildFoldersEdit } from "@/desktop/shell/DesktopLayout/build-page/worktree_prefs";
import { useBotsStore } from "@/features/sessions";
import { appendSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/use_session_draft";
import { agentControlPort } from "@/shared/lib/agent_control_port";
import * as desktopAgentControl from "@/native/agent_control";
import {
  appendWorkDraft,
  openWorkDraft,
  workDraftRoute,
  workDraftTargets,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/work_draft";
import { provideSubagentContinue } from "@/desktop/shell/DesktopLayout/build-page/subagent_continue";
import { useFocusedRoute } from "@/desktop/shell/DesktopLayout/navbar/SpaceNavigator";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcut_types";
import { allBrowsingData, clearBrowsingData, personStore } from "@/features/browser";
import { screenAudioPort } from "@/features/voice";
import { botSchedulePort } from "@/shared/lib/bot_schedule_port";
import {
  projectRepositoryPort,
  followProjectCheckouts,
  blankOfficeFilesPort,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";

liveAgentsPort.provide({ list: listLiveAgents, route: liveAgentRoute });
provideBuildHere();
provideSubagentContinue();
botSchedulePort.provide({
  create: async (input) =>
    (
      await import("@/desktop/shell/DesktopLayout/workflows/workflow_files")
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
  const { runElsewhere } = await import("@/features/remote-projects/remote_project_commands");
  return runElsewhere(command, args, folder);
};
signOutSheetPort.provide(openSignOutSheet);
screenAudioPort.provide(async (room, onStopped) => {
  const { shareScreenAudio } = await import("@/features/voice/calls/screen_audio");
  return shareScreenAudio(room, onStopped);
});
pageNativeRoutesPort.provide(async () => [
  (await import("@/features/spaces/page/page_api_import")).handleImport,
]);
pageExportPort.provide(async (...args) =>
  (await import("@/features/spaces/page/page_export")).exportPageAs(...args),
);
blankOfficeFilesPort.provide({
  createBlankDocxBytes: () =>
    import("@/features/spaces/docs/docs_native").then((m) => m.createBlankDocxBytes()),
  createBlankXlsxBytes: () =>
    import("@/features/spaces/sheets/sheets_native").then((m) => m.createBlankXlsxBytes()),
  createBlankPptxBytes: () =>
    import("@/features/spaces/slides/slides_native").then((m) => m.createBlankPptxBytes()),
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
