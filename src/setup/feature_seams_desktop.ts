import "./feature_seams_shared";
import { channelHostingPort } from "@/features/spaces/chat/chat_agent_ports";
import { ChannelHostingSection } from "@/features/agents";
import { taskDispatchPort } from "@/features/spaces/tasks/project_ports";
import {
  confirmAndQueueTaskDispatch,
  getLastCheckouts,
} from "@/features/spaces/tasks/task_dispatch";
import { useSessionRegistry } from "@/features/sessions";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistence_port";
import { desktopBotsPersistence, desktopSessionsPersistence } from "@/features/sessions/desktop_persistence";
import { workflowFamilyPort } from "@/shared/lib/workflow_family_port";
import { clearRequestTraces, followRequestTraces } from "@/api/client/request_traces";
import { useUserStore } from "@/features/account/core";
import { invoke } from "@tauri-apps/api/core";
import { createElement } from "react";
import { Navigate } from "react-router-dom";
import {
  accountResets,
  deviceDataErasers,
  hostTransportPort,
  openSignOutSheet,
  relayHostTransport,
} from "@/features/account";
import {
  MistyMarkdown,
  deviceReadinessProbePort,
  draftRequestForAgent,
  listEngines,
  loadAgentChannelPage,
  loadAgentChannel,
  loadAgentThread,
  useThreadStore,
  useComputerKit,
  openAgentThread,
  resetAiSurfaceAccountState,
  sendThreadMessage,
  startTaskThread,
  thisComputerDeviceId,
  useAiSurfaceAdapter,
} from "@/features/agents";
import { repositoryForgeAPI, skillsAndProjectAPI } from "@/features/agents/project_repository";
import { signOutSheetPort } from "@/features/account/account_seams";
import { lazyTool } from "@misty/ui";
import {
  canvasExportPort,
  canvasLinksIndexerPort,
  canvasNativeRoutesPort,
  exportCanvasAs,
  handleHistory,
  handleImport,
  handleLinks,
  type CanvasIndexEntry,
} from "@/features/spaces/canvas";
import { cliAPI, engineConfigHost } from "@/features/engine-config/host";
import {
  dockLeaves,
  spacesDirectory,
  switchSpaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceStore,
  useWorkspaceViewTitle,
} from "@/features/app-windows";
import { loadLinkPreview } from "@/features/files";
import { linkPreviewPort } from "@/shared/lib/link_preview_port";
import { workspaceViewTitlePort } from "@/shared/lib/workspace_title_port";
import { shellNavigationPort } from "@/shell/shell_navigation_port";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useAttentionCounts } from "@/desktop/shell/DesktopLayout/attention";
import { LibrarySpaceSwitcher } from "@/desktop/shell/DesktopLayout/LibrarySpaceSwitcher";
import { useFocusedRoute } from "@/desktop/shell/DesktopLayout/SpaceNavigator";
import { remoteBotPath, useRemoteBots } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcut_types";
import {
  allBrowsingData,
  browserLibrary,
  clearBrowsingData,
  personStore,
} from "@/features/browser";
import { screenAudioPort, shareScreenAudio, voiceThreadPort } from "@/features/voice";
import {
  agentChannelPagePort,
  desktopHubPort,
  computerKitPort,
  librarySpaceSwitcherPort,
  projectRepositoryPort,
  followProjectCheckouts,
  agentReadiness,
  agentRequests,
  blankOfficeFilesPort,
  chatAiSurface,
  hubRunSenderPort,
  beginTeamHandoff,
  mentionRunAsks,
  remoteBotsPort,
  teamHandoff,
  openAgentThreadPort,
  startTaskThreadPort,
  useAgentsNotReady,
  useMentionRunAsks,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";

shellNavigationPort.provide({
  switchSpace: switchSpaceWindow,
  openRoute: (route) => requestOpenRoute(route),
  useFocusedRoute,
  useAttentionCounts,
  useActiveSpace: useWindowSpace,
});
workspaceViewTitlePort.provide(useWorkspaceViewTitle);
linkPreviewPort.provide(loadLinkPreview);
const loadHub = async () => ({
  default: function RetiredHubRedirect(_props: { spaceId: string }) {
    return createElement(Navigate, { to: "/work", replace: true });
  },
});
desktopHubPort.provide({ Page: lazyTool(loadHub), preload: loadHub });
channelHostingPort.provide(ChannelHostingSection);
taskDispatchPort.provide({
  confirmAndQueueTaskDispatch,
  getLastCheckouts,
  listSessions: () => useSessionRegistry.getState().listAgentSessions(),
});
projectRepositoryPort.provide({
  Views: lazyTool(async () => ({
    default: (await import("@/features/spaces/tasks/ProjectRepositoryViews"))
      .ProjectRepositoryViews,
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
const checkouts = followProjectCheckouts(desktopScope, async (account, path) => {
  const git = await invoke<{ repo_root: string } | null>("host_git_info", { account, path });
  return git?.repo_root === path;
});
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
const DesktopAgentChannelPage = lazyTool(loadAgentChannelPage);
agentChannelPagePort.provide((props) => createElement(DesktopAgentChannelPage, props));
librarySpaceSwitcherPort.provide((props) => createElement(LibrarySpaceSwitcher, props));
openAgentThreadPort.provide((agentId, threadId) => openAgentThread(agentId, threadId));
startTaskThreadPort.provide(startTaskThread);
workflowFamilyPort.provide(async (query, signal) => {
  const { readWorkflowFamily } = await import("@/features/spaces/agent_workspace/workflow_family");
  return readWorkflowFamily(query, signal);
});
signOutSheetPort.provide(openSignOutSheet);
screenAudioPort.provide(shareScreenAudio);
computerKitPort.provide(useComputerKit);
voiceThreadPort.provide({
  async open(channel) {
    await loadAgentChannel(channel);
    const thread = useThreadStore
      .getState()
      .channels[channel.channelId]?.threads.find((item) => item.main);
    if (!thread) return;
    await loadAgentThread({ ...channel, threadId: thread.id });
    return thread.id;
  },
  ownDeviceId: thisComputerDeviceId,
  send: (place, text, targetDeviceId) =>
    sendThreadMessage(place, place.agentId, text, targetDeviceId ? { targetDeviceId } : undefined),
  messages: (threadId) => useThreadStore.getState().threads[threadId]?.messages ?? [],
  subscribe: useThreadStore.subscribe,
});
canvasLinksIndexerPort.provide((state) => invoke<CanvasIndexEntry>("canvas_links_index", state));
canvasNativeRoutesPort.provide([handleImport, handleHistory, handleLinks]);
canvasExportPort.provide((format, doc, title) =>
  exportCanvasAs(format as Parameters<typeof exportCanvasAs>[0], doc, title),
);
blankOfficeFilesPort.provide({
  createBlankDocxBytes: () =>
    import("@/features/spaces/docs/docs_native").then((m) => m.createBlankDocxBytes()),
  createBlankXlsxBytes: () =>
    import("@/features/spaces/sheets/sheets_native").then((m) => m.createBlankXlsxBytes()),
  createBlankPptxBytes: () =>
    import("@/features/spaces/slides/slides_native").then((m) => m.createBlankPptxBytes()),
});
teamHandoff.provide(beginTeamHandoff);
remoteBotsPort.provide({
  useBots: useRemoteBots,
  routeFor: (botId) => remoteBotPath(botId),
});
mentionRunAsks.provide(useMentionRunAsks);
chatAiSurface.provide(useAiSurfaceAdapter);
agentRequests.provide(draftRequestForAgent);
agentReadiness.provide(useAgentsNotReady);

accountResets.listen((previousAccountId) => {
  clearRequestTraces();
  resetAiSurfaceAccountState(previousAccountId);
});

deviceDataErasers.listen(async () => {
  if (personStore()) await clearBrowsingData(allBrowsingData);
  await browserLibrary.clearWebsiteData({ kinds: ["cookies", "cache"], since: 0 });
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

deviceReadinessProbePort.provide(async () => {
  const engines = await listEngines();
  // Gemini sign-in stays inside the CLI. An installed binary alone cannot
  // attest that this device is ready to handle requests from another device.
  const installed = engines.filter((engine) => engine.installed && engine.id !== "gemini");
  const checks = await Promise.all(
    installed.map(async (engine) => {
      const status = await cliAPI.signedIn(engine.id).catch(() => null);
      return status?.signedIn === false ? null : engine.id.toLowerCase();
    }),
  );
  return checks.filter((id): id is string => Boolean(id));
});

hubRunSenderPort.provide({
  ownDeviceId: () => thisComputerDeviceId(),
  send: (place, agentId, prompt, options) => sendThreadMessage(place, agentId, prompt, options),
});

hostTransportPort.provide(relayHostTransport);
sessionsPersistencePort.provide(desktopSessionsPersistence);
botsPersistencePort.provide(desktopBotsPersistence);
