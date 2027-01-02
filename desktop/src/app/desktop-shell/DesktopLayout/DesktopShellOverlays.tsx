import { useEffect } from "react";
import { apiRequest } from "@api/client/request";
import { useSessionsStore } from "@features/account";
import { useUserStore } from "@features/account/core";
import { AgentJobWorker } from "@features/agents";
import { AgentBrowserPip } from "@features/agents";
import { spaceWindow, useWorkspaceStore } from "@app/windows";
import { BrowserMigrationDialog, BrowserRuntimeBridge } from "@features/browser";
import { CalendarMigrationDialog } from "@features/calendar";
import { commandRegistry } from "@shared/commands";
import { recordNotification } from "@features/settings/notifications";
import type { SpaceEvent } from "@features/spaces";
import { spaceArtifactEvent } from "@features/spaces/artifacts";
import { spaceArtifactsPath, spaceTasksPath } from "@features/spaces";
import {
  DocumentSearchDialog,
  LibraryMigrationDialog,
  openDocumentSearchDialog,
  SocialMigrationDialog,
} from "@features/spaces/spaceScreens";
import { UnsavedCloseGuard } from "@features/account/sync";
import {
  openWhatsNewTourDialog,
  WhatsNewTourDialog,
} from "@features/account/updater/WhatsNewTourDialog";
import {
  openReportProblemDialog,
  ReportProblemDialog,
} from "@features/agents/engine-config/performance";
import { ambientMusic } from "@app/windows/core";
import "@app/windows/core";
import { syncNotificationPreferencesFromServer } from "@shared/lib/notificationPreferences";
import {
  MIGRATION_SURFACE_ORDER,
  MIGRATION_SURFACES,
  openMigrationModal,
  useMigrationModalStore,
} from "@features/account/migrations";
import { useBotEventTriggersWatcher } from "@features/bots/botEventTriggerWatcher";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { DeferUntilIdle } from "./startup/DeferUntilIdle";
import { SettingsOverlay } from "@features/settings/shell/SettingsOverlays";
import { globalScopeKey, useNavigationOwner } from "@app/shell/shellModes";
import { useBuildThreadsSync } from "@features/build/buildThreadsSync";
import { useAgentNews } from "./inbox/agentNews";
import { DraftsDialog } from "@features/build/DraftsDialog";
import { openDraftsDialog, useDraftsSync } from "@features/build/draftsSync";
import { SessionImportDialog } from "@features/build/SessionImportDialog";
import { AutomationsMigrationDialog } from "@features/automations/import/AutomationsMigrationDialog";
import { BuildListKeeper } from "@features/build/list/BuildListKeeper";
import { openShareOnXDialog, ShareOnXDialog } from "@features/build/ShareOnXDialog";

export function DesktopShellOverlays(props: {
  settingsOpen: boolean;
  onCloseSettings: () => void;
  userId: string | undefined;
}) {
  useDraftsSync(props.userId ?? "", Boolean(props.userId));
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const syncAccount = account && account !== "local" ? account : (props.userId ?? "");
  useBuildThreadsSync(syncAccount, scope, Boolean(props.userId && syncAccount));
  useBotEventTriggersWatcher(props.userId);
  useAgentNews(scope);

  const currentDeviceId = useSessionsStore(
    (state) => state.sessions?.find((row) => row.current)?.device_id ?? undefined,
  );

  useEffect(() => {
    if (!props.userId) return;
    void syncNotificationPreferencesFromServer(apiRequest, currentDeviceId);
  }, [props.userId, currentDeviceId]);

  useEffect(() => {
    if (!props.userId || typeof window === "undefined") return;
    const onArtifactEvent = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.type !== "artifact.comment.mentioned") return;
      const payload = event.payload ?? {};
      const me = props.userId || useUserStore.getState().me?.id;
      const mentioned = Array.isArray(payload.mentioned_user_ids)
        ? payload.mentioned_user_ids.map(String)
        : [];
      const actor = typeof payload.actor_user_id === "string" ? payload.actor_user_id : "";
      if (!me || actor === me || !mentioned.includes(me)) return;
      const who =
        typeof payload.actor_name === "string" && payload.actor_name.trim()
          ? payload.actor_name.trim()
          : "A teammate";
      const name =
        typeof payload.artifact_name === "string" && payload.artifact_name.trim()
          ? payload.artifact_name.trim()
          : "an artifact";
      const artifactId =
        typeof payload.artifact_id === "string" && payload.artifact_id ? payload.artifact_id : "";
      const threadId =
        typeof payload.thread_id === "string" && payload.thread_id ? payload.thread_id : "";
      const replyId =
        typeof payload.reply_id === "string" && payload.reply_id ? payload.reply_id : "";
      const body =
        typeof payload.body === "string" && payload.body.trim()
          ? payload.body.trim()
          : typeof payload.excerpt === "string" && payload.excerpt.trim()
            ? payload.excerpt.trim()
            : undefined;
      const route =
        event.space_id && artifactId ? spaceArtifactsPath(event.space_id, artifactId) : undefined;
      recordNotification({
        dedupeKey: `artifact-comment-mention:${event.space_id}:${artifactId}:${threadId}:${replyId}`,
        severity: "needs_action",
        source: "mention",
        title: `${who} mentioned you in ${name}`,
        body,
        route,
        actorName: who,
      });
    };
    window.addEventListener(spaceArtifactEvent, onArtifactEvent);
    return () => window.removeEventListener(spaceArtifactEvent, onArtifactEvent);
  }, [props.userId]);

  useEffect(
    () =>
      commandRegistry.register({
        id: "workbench.drafts",
        title: () => "Drafts",
        keywords: () => [
          "draft",
          "drafts",
          "unsent",
          "show unsent drafts",
          "composer",
          "saved drafts",
        ],
        run: () => openDraftsDialog(),
      }),
    [],
  );

  const openMigrationSurface = useMigrationModalStore((state) => state.openSurface);
  useEffect(() => {
    if (openMigrationSurface !== "tasks") return;
    const sid = spaceWindow().spaceId;
    if (sid) requestOpenRoute(spaceTasksPath(sid));
  }, [openMigrationSurface]);

  useEffect(() => {
    const cleanups = MIGRATION_SURFACE_ORDER.map((surfaceId) => {
      const spec = MIGRATION_SURFACES[surfaceId];
      return commandRegistry.register({
        id: `migrations.${surfaceId}`,
        title: () => spec.commandTitle,
        keywords: () => [...spec.keywords],
        available: () => (spec.scope === "space" ? Boolean(spaceWindow().spaceId) : true),
        run: () => openMigrationModal(surfaceId),
      });
    });
    return () => cleanups.forEach((off) => off());
  }, []);

  useEffect(() => {
    const cleanups = [
      commandRegistry.register({
        id: "library.search-documents",
        title: () => "Search inside documents",
        keywords: () => ["search", "documents", "artifacts", "pages", "grep", "regex", "library"],
        available: () => Boolean(spaceWindow().spaceId),
        run: () => {
          const sid = spaceWindow().spaceId;
          if (sid) openDocumentSearchDialog(sid);
        },
      }),
      commandRegistry.register({
        id: "workbench.reopen-closed-tab",
        title: () => "Reopen closed tab",
        keywords: () => ["reopen", "closed", "tab", "undo close", "recent tabs"],
        shortcutId: "workspace.reopen_tab",
        available: () => useWorkspaceStore.getState().closedItems.length > 0,
        run: () => {
          const restored = useWorkspaceStore.getState().reopenClosedView(0);
          if (restored) requestOpenRoute(restored.route);
        },
      }),
      commandRegistry.register({
        id: "workbench.share-on-x",
        title: () => "Share a picture on X",
        keywords: () => ["share", "twitter", "x", "screenshot", "card", "post"],
        run: () =>
          openShareOnXDialog({
            title: "Built with Misty",
            excerpt: "Shipping faster with agents, live documents, and isolated worktrees.",
          }),
      }),
      commandRegistry.register({
        id: "app.whats-new-tour",
        title: () => "What's new tour",
        keywords: () => ["tour", "whats new", "guide", "onboarding", "bots", "before after"],
        run: () => openWhatsNewTourDialog(),
      }),
      commandRegistry.register({
        id: "app.report-problem",
        title: () => "Report a problem",
        keywords: () => ["bug", "report", "issue", "problem", "feedback", "support", "github"],
        run: () => openReportProblemDialog(),
      }),
      commandRegistry.register({
        id: "app.toggle-ambient-music",
        title: () => "Toggle background music",
        keywords: () => ["music", "soundtrack", "ambient", "lofi", "rain", "focus", "audio"],
        run: () => ambientMusic.toggle(),
      }),
    ];
    return () => cleanups.forEach((off) => off());
  }, []);

  return (
    <>
      <SettingsOverlay open={props.settingsOpen} onClose={props.onCloseSettings} />
      <DraftsDialog />
      <SessionImportDialog />
      <AutomationsMigrationDialog />
      <CalendarMigrationDialog />
      <LibraryMigrationDialog />
      <BrowserMigrationDialog />
      <SocialMigrationDialog />
      <BuildListKeeper />
      <DocumentSearchDialog />
      <ShareOnXDialog />
      <WhatsNewTourDialog />
      <ReportProblemDialog />
      <AgentBrowserPip />
      <UnsavedCloseGuard />
      <BrowserRuntimeBridge />
      <DeferUntilIdle>
        <AgentJobWorker />
      </DeferUntilIdle>
    </>
  );
}
