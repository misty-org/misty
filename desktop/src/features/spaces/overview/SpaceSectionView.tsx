import { useAuth } from "@/features/account";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { withMobileAttachment } from "@/shared/platform/MobileSurface";
import { EmptyState, ErrorState, PaneLoading, ToolSuspense, lazyTool } from "@misty/ui";
import { useEffect } from "react";
import { Navigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import { voiceChannelPage } from "@/features/spaces/calls_port";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import {
  nativeEditorsPort,
  type NativeEditorsBundle,
} from "@/features/spaces/overview/section_ports";

async function loadChat() {
  const { SpaceChatEntry } = await import("@/features/spaces/chat/SpaceChatEntry");
  return { default: SpaceChatEntry };
}
const Chat = lazyTool(loadChat);
async function loadTasks() {
  const { TasksPage } = await import("@/features/spaces/tasks/TasksPage");
  return { default: TasksPage };
}
const Tasks = lazyTool(loadTasks);
async function loadLibrary() {
  const { LibraryPage } = await import("@/features/spaces/library/LibraryPage");
  return { default: LibraryPage };
}
const Library = lazyTool(loadLibrary);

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
    case "tasks":
      await loadTasks();
      break;
    case "artifacts":
      await loadLibrary();
      break;
    case "voice":
      await loadVoice();
      break;
    case "docs":
    case "slides":
    case "sheets":
    case "page":
    case "whiteboard":
    case "file":
      await nativeEditorsPort.maybe()?.preload(section);
      break;
  }
}

/** The editor each address of the Library opens in. */
const editorNames: Record<string, Exclude<keyof NativeEditorsBundle, "preload"> | undefined> = {
  page: "Page",
  docs: "Docs",
  slides: "Slides",
  sheets: "Sheets",
  whiteboard: "Whiteboard",
  file: "File",
};

const sectionTabTitles: Record<string, string> = {
  tasks: "Tasks",
  artifacts: "Library",
};

export function SpaceSectionView(props: {
  spaceId: string;
  section: string;
  itemId?: string;
  taskSearch?: string;
  workspaceTabId?: string;
}) {
  const { spaceId, itemId = "" } = props;
  const section = props.section || "tasks";
  const { user, transitioning } = useAuth();
  const shown = useWorkspaceViewShown();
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

  const editors = nativeEditorsPort.maybe();
  const editorName = editorNames[section];
  const editor = (id: string) => {
    const Editor = editorName && editors?.[editorName];
    return Editor ? (
      <Editor key={id} spaceId={spaceId} artifactId={id} workspaceTabId={props.workspaceTabId} />
    ) : (
      <EmptyState title="This page can’t open here" />
    );
  };

  return (
    <div
      className={
        props.taskSearch !== undefined
          ? "relative h-full min-h-0 overflow-hidden pb-(--inset-bottom)"
          : "relative h-full min-h-0 overflow-hidden"
      }
    >
      <ToolSuspense label="Loading page" what="the page">
        {section === "agents" || section === "hub" ? (
          shown ? (
            <Navigate to="/work" replace />
          ) : null
        ) : section === "tasks" ? (
          <Tasks space={space} initialSearch={props.taskSearch} />
        ) : section === "artifacts" ? (
          <Library spaceId={spaceId} />
        ) : editorName ? (
          <Library spaceId={spaceId} itemId={itemId} editor={editor} />
        ) : section === "voice" ? (
          <Voice spaceId={spaceId} channelId={itemId} workspaceTabId={props.workspaceTabId} />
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
