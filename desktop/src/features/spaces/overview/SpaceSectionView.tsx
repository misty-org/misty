import { useAuth } from "@features/account";
import { useWorkspaceViewTitle } from "@app/windows";
import { EmptyState, ErrorState, PaneLoading, ToolSuspense, lazyTool } from "@misty-ui/desktop";
import { useEffect, type ComponentType } from "react";
import { useShallow } from "zustand/react/shallow";
import { useSpacesStore } from "@features/spaces/list/useSpacesStore";

interface EditorProps {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}

const loaders = {
  chat: async () => ({
    default: (await import("@features/spaces/chat/SpaceChatEntry")).SpaceChatEntry,
  }),
  tasks: async () => ({ default: (await import("@features/spaces/tasks/TasksPage")).TasksPage }),
  artifacts: async () => ({
    default: (await import("@features/spaces/library/LibraryPage")).LibraryPage,
  }),
  voice: async () => ({
    default: (await import("@features/spaces/voice/calls/VoiceChannelPage")).VoiceChannelPage,
  }),
  page: async () => ({ default: (await import("@features/spaces/note/NoteRoute")).NoteRoute }),
  docs: async () => ({ default: (await import("@features/spaces/docs/DocsPage")).DocsPage }),
  slides: async () => ({
    default: (await import("@features/spaces/slides/SlidesRoute")).SlidesRoute,
  }),
  sheets: async () => ({
    default: (await import("@features/spaces/sheets/SheetsRoute")).SheetsRoute,
  }),
  whiteboard: async () => ({
    default: (await import("@features/spaces/whiteboard/WhiteboardRoute")).WhiteboardRoute,
  }),
  file: async () => ({ default: (await import("@features/spaces/file/FilePage")).FilePage }),
};

const Chat = lazyTool(loaders.chat);
const Tasks = lazyTool(loaders.tasks);
const Library = lazyTool(loaders.artifacts);
const Voice = lazyTool(loaders.voice);

/** What each address of the Library opens in. Files are anything Misty shows but doesn't edit. */
const editors: Partial<Record<string, ComponentType<EditorProps>>> = {
  page: lazyTool(loaders.page),
  docs: lazyTool(loaders.docs),
  slides: lazyTool(loaders.slides),
  sheets: lazyTool(loaders.sheets),
  whiteboard: lazyTool(loaders.whiteboard),
  file: lazyTool(loaders.file),
};

const chatSections = ["home", "settings", "social", "chat"];

export async function preloadSpaceSection(section: string) {
  const name = chatSections.includes(section) ? "chat" : section;
  if (Object.hasOwn(loaders, name)) await loaders[name as keyof typeof loaders]();
}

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
  // Every other section names its own tab.
  useWorkspaceViewTitle(props.workspaceTabId, section === "artifacts" ? "Library" : "");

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

  const Editor = editors[section];
  return (
    <div
      className={
        "relative h-full min-h-0 overflow-hidden"
      }
    >
      <ToolSuspense label="Loading page" what="the page">
        {section === "tasks" ? (
          <Tasks key={spaceId} space={space} />
        ) : section === "artifacts" ? (
          <Library key={spaceId} spaceId={spaceId} />
        ) : Editor ? (
          <Library
            key={spaceId}
            spaceId={spaceId}
            itemId={itemId}
            editor={(id) => (
              <Editor
                key={id}
                spaceId={spaceId}
                artifactId={id}
                workspaceTabId={props.workspaceTabId}
              />
            )}
          />
        ) : section === "voice" ? (
          <Voice
            key={`${spaceId}:${itemId}`}
            spaceId={spaceId}
            channelId={itemId}
            workspaceTabId={props.workspaceTabId}
          />
        ) : chatSections.includes(section) ? (
          <Chat
            key={spaceId}
            spaceId={spaceId}
            spaceName={space.name}
            workspaceTabId={props.workspaceTabId}
          />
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
