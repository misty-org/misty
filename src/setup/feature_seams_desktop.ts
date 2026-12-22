import "./feature_seams_shared";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistence_port";
import {
  desktopBotsPersistence,
  desktopSessionsPersistence,
} from "@/features/sessions/desktop_persistence";
import { clearRequestTraces, followRequestTraces } from "@/api/client/request_traces";
import { useUserStore } from "@/features/account/core";
import { invoke } from "@tauri-apps/api/core";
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
import { loadLinkPreview } from "@/features/files";
import { linkPreviewPort } from "@/shared/lib/link_preview_port";
import { workspaceViewTitlePort } from "@/shared/lib/workspace_title_port";
import { shellNavigationPort } from "@/shell/shell_navigation_port";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { liveAgentsPort } from "@/shared/lib/live_agents_port";
import {
  listLiveAgents,
  liveAgentRoute,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/live_agents";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import {
  openWorkDraft,
  workDraftTargets,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/work_draft";
import { useAttentionCounts } from "@/desktop/shell/DesktopLayout/attention";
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
import { screenAudioPort, shareScreenAudio } from "@/features/voice";
import {
  projectRepositoryPort,
  followProjectCheckouts,
  blankOfficeFilesPort,
  beginTeamHandoff,
  remoteBotsPort,
  teamHandoff,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";

liveAgentsPort.provide({ list: listLiveAgents, route: liveAgentRoute });
workDraftPort.provide({ targets: workDraftTargets, open: openWorkDraft });
shellNavigationPort.provide({
  switchSpace: switchSpaceWindow,
  openRoute: (route) => requestOpenRoute(route),
  useFocusedRoute,
  useAttentionCounts,
  useActiveSpace: useWindowSpace,
});
workspaceViewTitlePort.provide(useWorkspaceViewTitle);
linkPreviewPort.provide(loadLinkPreview);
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
signOutSheetPort.provide(openSignOutSheet);
screenAudioPort.provide(shareScreenAudio);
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

accountResets.listen(clearRequestTraces);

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

hostTransportPort.provide(relayHostTransport);
sessionsPersistencePort.provide(desktopSessionsPersistence);
botsPersistencePort.provide(desktopBotsPersistence);
