import { useAuth } from "@/features/account";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { withMobileAttachment } from "@/shared/platform/MobileSurface";
import { EmptyState, ErrorState, PaneLoading, ToolSuspense, lazyTool } from "@misty/ui";
import { useEffect } from "react";
import { Navigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import { voiceChannelPage } from "@/features/spaces/apps/app_calls";
import { MobileArtifactViewer } from "@/features/spaces/artifacts/MobileArtifactViewer";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { desktopHubPort, nativeEditorsPort } from "@/features/spaces/overview/section_ports";

async function loadChat() {
  const { SpaceChatEntry } = await import("@/features/spaces/chat/SpaceChatEntry");
  return { default: SpaceChatEntry };
}
const Chat = lazyTool(loadChat);
async function loadAgents() {
  const { SpaceAgentsPage } = await import("./SpaceAgentsPage");
  return { default: SpaceAgentsPage };
}
const Agents = lazyTool(loadAgents);
async function loadTasks() {
  const { TasksPage } = await import("@/features/spaces/tasks/TasksPage");
  return { default: TasksPage };
}
const Tasks = lazyTool(loadTasks);
async function loadArtifacts() {
  const { LibraryPage } = await import("@/features/spaces/library/LibraryPage");
  return { default: LibraryPage };
}
const Artifacts = lazyTool(loadArtifacts);
async function loadAssistant() {
  return import("./SpaceAssistant");
}
const Assistant = lazyTool(loadAssistant);

async function loadVoice() {
  return { default: voiceChannelPage.get() };
}
const Voice = withMobileAttachment(lazyTool(loadVoice), { ownsMobileChrome: true });

export async function preloadSpaceSection(section: string) {
  switch (section) {
    case "home":
    case "settings":
    case "social":
    case "chat":
      await loadChat();
      break;
    case "hub":
      await (desktopHubPort.maybe()?.preload() ?? loadTasks());
      break;
    case "agents":
      await loadAgents();
      break;
    case "tasks":
      await loadTasks();
      break;
    case "artifacts":
      await loadArtifacts();
      break;
    case "ai":
      await loadAssistant();
      break;
    case "voice":
      await loadVoice();
      break;
    case "docs":
    case "slides":
    case "sheets":
    case "canvas":
    case "whiteboard":
      await nativeEditorsPort.maybe()?.preload(section);
      break;
  }
}

const sectionTabTitles: Record<string, string> = {
  hub: "Hub",
  agents: "Agents",
  tasks: "Projects",
  artifacts: "Library",
  ai: "main",
};

export function SpaceSectionView(props: {
  spaceId: string;
  section: string;
  itemId?: string;
  workspaceTabId?: string;
}) {
  const { spaceId, itemId = "" } = props;
  const section = props.section || "tasks";
  const { user, transitioning } = useAuth();
  const { spaces, snapshotReady, loading, error, load, loadSpace } = useSpacesStore(
    useShallow((state) => ({
      spaces: state.spaces,
      snapshotReady: state.snapshotReady,
      loading: state.loading,
      error: state.error,
      load: state.load,
      loadSpace: state.loadSpace,
    })),
  );
  const space = spaces.find((item) => item.id === spaceId);

  useEffect(() => {
    if (spaceId && user) void loadSpace(spaceId);
  }, [loadSpace, spaceId, user]);
  useWorkspaceViewTitleSafe(props.workspaceTabId, sectionTabTitles[section] ?? "");

  if (transitioning) return <PaneLoading label="Switching accounts" />;

  if (!snapshotReady && error) {
    return (
      <ErrorState
        title="Spaces could not be loaded"
        action={{
          label: "Try again",
          onClick: () => {
            void load({ force: true }).then(() => {
              if (useSpacesStore.getState().snapshotReady) void loadSpace(spaceId);
            });
          },
        }}
      />
    );
  }

  if (!snapshotReady || (!space && loading)) return <PaneLoading label="Loading page" />;

  if (!space) {
    return (
      <EmptyState
        title="This Space isn’t available"
        line="This Space may have been removed, or you may no longer have access."
      />
    );
  }

  const Hub = desktopHubPort.maybe()?.Page;
  const editors = nativeEditorsPort.maybe();
  const renderEditor = (kind: "Docs" | "Slides" | "Sheets" | "Canvas" | "Whiteboard") => {
    const Editor = editors?.[kind];
    if (Editor) {
      return <Editor spaceId={spaceId} artifactId={itemId} workspaceTabId={props.workspaceTabId} />;
    }
    return <MobileArtifactViewer spaceId={spaceId} artifactId={itemId} />;
  };

  return (
    <div className="relative h-full min-h-0 overflow-hidden">
      <ToolSuspense label="Loading page" what="the page">
        {section === "hub" && Hub ? (
          <Hub key={spaceId} spaceId={spaceId} />
        ) : section === "ai" ? (
          <Assistant
            key={spaceId}
            spaceId={spaceId}
            spaceName={space.name}
            workspaceTabId={props.workspaceTabId}
          />
        ) : section === "agents" ? (
          <Navigate to="/home/workbench" replace />
        ) : section === "tasks" || section === "hub" ? (
          <Tasks spaceId={spaceId} space={space} />
        ) : section === "artifacts" ? (
          <Artifacts spaceId={spaceId} />
        ) : section === "voice" ? (
          <Voice spaceId={spaceId} channelId={itemId} workspaceTabId={props.workspaceTabId} />
        ) : section === "docs" ? (
          renderEditor("Docs")
        ) : section === "slides" ? (
          renderEditor("Slides")
        ) : section === "sheets" ? (
          renderEditor("Sheets")
        ) : section === "canvas" ? (
          renderEditor("Canvas")
        ) : section === "whiteboard" ? (
          renderEditor("Whiteboard")
        ) : section === "home" ||
          section === "settings" ||
          section === "social" ||
          section === "chat" ? (
          <Chat spaceId={spaceId} spaceName={space.name} workspaceTabId={props.workspaceTabId} />
        ) : (
          <EmptyState
            title="This Space view isn’t available"
            line="Choose a Space tool from the sidebar."
          />
        )}
      </ToolSuspense>
    </div>
  );
}
