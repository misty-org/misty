import { useAuth } from "@/features/account";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import { EmptyState, ErrorState, PaneLoading, ToolSuspense, lazyTool } from "@misty/ui";
import { useEffect } from "react";
import { useShallow } from "zustand/react/shallow";
import { voiceChannelPage } from "@/features/spaces/apps/app_calls";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";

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
async function loadArtifacts() {
  const { LibraryPage } = await import("@/features/spaces/library/LibraryPage");
  return { default: LibraryPage };
}
const Artifacts = lazyTool(loadArtifacts);
async function loadVoice() {
  return { default: voiceChannelPage.get() };
}
const Voice = lazyTool(loadVoice);
async function loadDocs() {
  const { DocsPage } = await import("@/features/spaces/docs/DocsPage");
  return { default: DocsPage };
}
const Docs = lazyTool(loadDocs);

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
      await loadArtifacts();
      break;
    case "voice":
      await loadVoice();
      break;
    case "docs":
      await loadDocs();
      break;
  }
}

const sectionTabTitles: Record<string, string> = {
  tasks: "Projects",
  artifacts: "Library",
};

export function SpaceSectionView(props: {
  spaceId: string;
  section: string;
  itemId?: string;
  workspaceTabId?: string;
}) {
  const { spaceId, itemId = "" } = props;
  const section = props.section || "home";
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
  useWorkspaceViewTitle(props.workspaceTabId, sectionTabTitles[section] ?? "");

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

  return (
    <div className="relative h-full min-h-0 overflow-hidden">
      <ToolSuspense label="Loading page" what="the page">
        {section === "tasks" ? (
          <Tasks spaceId={spaceId} space={space} />
        ) : section === "artifacts" ? (
          <Artifacts spaceId={spaceId} />
        ) : section === "voice" ? (
          <Voice spaceId={spaceId} channelId={itemId} workspaceTabId={props.workspaceTabId} />
        ) : section === "docs" ? (
          <Docs spaceId={spaceId} artifactId={itemId} workspaceTabId={props.workspaceTabId} />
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
