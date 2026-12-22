import { SpaceSidebarLayout } from "./SpaceSidebarLayout";
import { useEffect } from "react";
import { useAuth } from "@/features/account";
import {
  placeChatsWithoutSpace,
  useAgentAccountId,
  useChatSectionsStore,
  useMistyStore,
  usePersonalAgentsStore,
} from "@/features/agents";
import { dockLeaves, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import type { Space } from "@/features/spaces";
import {
  SpaceInvitations,
  SpaceSections,
  SpaceSelector,
  useSpacesStore,
  useSpaceConversations,
  turnOnSecondFactor,
  useBlockedBySecondFactor,
  useWindowSpace,
} from "@/features/spaces";
import { ErrorState, PaneLoading } from "@misty/ui";
import { SidebarPlaces } from "./SidebarPlaces";
import { WorkbenchViews } from "./ModeSidebar";
import { openSidebarRoute } from "./space_navigation";

export function useFocusedRoute(): string {
  return useWorkspaceStore((state) => {
    const pane = dockLeaves(state.layout.root).find(
      (leaf) => leaf.id === state.layout.focusedPaneId,
    );
    return pane?.views.find((view) => view.id === pane.activeViewId)?.route ?? "";
  });
}

function WorkbenchSections({
  space,
  onOpen,
}: {
  space: Space;
  onOpen(view: WorkspaceView): void;
}) {
  const { conversations, error, retry } = useSpaceConversations(space.id);
  const needsSecondFactor = useBlockedBySecondFactor(
    space.id,
    Boolean(error) && !conversations.length,
    retry,
  );
  if (needsSecondFactor)
    return (
      <ErrorState
        inline
        title={`${space.name} asks for two-factor authentication`}
        line="Turn it on for your account to open this Space."
        action={{
          label: turnOnSecondFactor.label,
          variant: "secondary",
          onClick: turnOnSecondFactor.onSelect,
        }}
      />
    );
  const channelError =
    error && !conversations.length ? (
      <ErrorState
        inline
        title="Channels couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : null;

  return (
    <>
      {channelError}
      <WorkbenchViews onOpen={onOpen} />
    </>
  );
}

function NoSpace({ onOpen }: { onOpen(view: WorkspaceView): void }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <nav
        className="mt-3 flex flex-none flex-col gap-0.5"
        aria-label="Places"
        data-misty-window-drag-block="true"
      >
        <SidebarPlaces onOpen={onOpen} />
      </nav>
      <div className="mt-1.5 flex-none">
        <SpaceInvitations />
      </div>
    </div>
  );
}

export function SpaceNavigator({
  onOpen,
  mode,
  spaceId,
}: {
  onOpen(view: WorkspaceView): void;
  mode?: "humans" | "workbench";
  spaceId?: string | null;
}) {
  const accountId = useAgentAccountId();
  const windowSpace = useWindowSpace();
  const chosenSpace = useSpacesStore((s) =>
    spaceId ? s.spaces.find((item) => item.id === spaceId) : undefined,
  );
  const space = spaceId !== undefined ? chosenSpace : windowSpace;
  const hasSpaces = useSpacesStore((state) => state.spaces.length > 0);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const { sessionExpired } = useAuth();
  const spacesPending = useSpacesStore((state) => !sessionExpired && state.loading && !state.error);
  const route = useFocusedRoute();
  useEffect(() => {
    void useChatSectionsStore
      .getState()
      .load(accountId)
      .catch(() => undefined);
    const chats = useMistyStore.getState();
    chats.setAccount(accountId);
    void Promise.all([usePersonalAgentsStore.getState().load(accountId), chats.loadConversations()])
      .then(() => placeChatsWithoutSpace())
      .catch(() => undefined);
  }, [accountId]);

  if (ready && !hasSpaces) return <NoSpace onOpen={onOpen} />;

  if (mode === "workbench")
    return (
      <>
        <SpaceInvitations />
        {space ? (
          <WorkbenchSections
            key={JSON.stringify([accountId, space.id, mode])}
            space={space}
            onOpen={onOpen}
          />
        ) : (
          <PaneLoading label="Loading Spaces" inline />
        )}
      </>
    );
  return (
    <SpaceSidebarLayout
      heading={!mode && space ? <SpaceSelector space={space} /> : null}
      places={!mode && <SidebarPlaces onOpen={onOpen} />}
    >
      {space ? (
        <SpaceSections
          key={JSON.stringify([accountId, space.id, mode])}
          space={space}
          route={route}
          open={(path) => openSidebarRoute(path, onOpen)}
        />
      ) : spacesPending ? (
        <PaneLoading label="Loading Spaces" inline />
      ) : null}
    </SpaceSidebarLayout>
  );
}
