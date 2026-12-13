import "./feature_seams_shared";
import { invoke } from "@tauri-apps/api/core";
import { createElement } from "react";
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
  openAgentThread,
  resetAiSurfaceAccountState,
  sendThreadMessage,
  startTaskThread,
  thisComputerDeviceId,
  useAiSurfaceAdapter,
  useProjectStarts,
} from "@/features/agents";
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
  useWorkspaceStore,
  useWorkspaceViewTitle,
} from "@/features/app-windows";
import { loadLinkPreview } from "@/features/files";
import { linkPreviewPort } from "@/shared/lib/link_preview_port";
import { workspaceViewTitlePort } from "@/shared/lib/workspace_title_port";
import { shellNavigationPort } from "@/shell/shell_navigation_port";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useAttentionCounts } from "@/desktop/shell/DesktopLayout/attention";
import { useFocusedRoute } from "@/desktop/shell/DesktopLayout/SpaceNavigator";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcut_types";
import { browserLibrary } from "@/features/browser";
import { screenAudioPort, shareScreenAudio } from "@/features/voice";
import {
  agentChannelPagePort,
  agentReadiness,
  agentRequests,
  blankOfficeFilesPort,
  chatAiSurface,
  hubRunSenderPort,
  expectOwnMentions,
  mentionRunAsks,
  mentionRunner,
  openAgentThreadPort,
  projectStartsPort,
  runOwnMentions,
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
const DesktopAgentChannelPage = lazyTool(loadAgentChannelPage);
agentChannelPagePort.provide((props) => createElement(DesktopAgentChannelPage, props));
projectStartsPort.provide(useProjectStarts);
openAgentThreadPort.provide((agentId, threadId) => openAgentThread(agentId, threadId));
startTaskThreadPort.provide(startTaskThread);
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
mentionRunner.provide({ expectOwnMentions, runOwnMentions });
mentionRunAsks.provide(useMentionRunAsks);
chatAiSurface.provide(useAiSurfaceAdapter);
agentRequests.provide(draftRequestForAgent);
agentReadiness.provide(useAgentsNotReady);

accountResets.listen((previousAccountId) => {
  resetAiSurfaceAccountState(previousAccountId);
});

deviceDataErasers.listen(async () => {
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
  const installed = engines.filter((engine) => engine.installed);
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
