import { useEffect, useState } from "react";
import { Link2 } from "lucide-react";
import {
  ErrorState,
  IconButton,
  LargeTitleHeader,
  PaneLoading,
  StackPage,
  Surface,
} from "@misty/ui";
import { NoSpaces, SpaceInvitations, useSpacesStore } from "@/features/spaces";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { JoinWithInviteDialog } from "./SpaceDialogs";
import { SpaceSwitcher } from "@/features/spaces/chat/sidebar/SpaceSwitcher";
import { SpaceSections } from "@/features/spaces/chat/sidebar/SpaceSections";
import { SpaceSidebarLayout } from "@/features/spaces/chat/sidebar/SpaceSidebarLayout";
import {
  ChatsViewToggle,
  ModeSidebarHeader,
  type ChatsViewMode,
} from "@/features/spaces/chat/sidebar/ModeSidebar";
import { DirectMessagesSidebar } from "@/features/spaces/chat/sidebar/DirectMessagesSidebar";
import { shellOpenRoute, useShellAttentionCounts } from "@/shell/shell_navigation_port";

export function SpacesScreen() {
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const error = useSpacesStore((state) => state.error);
  const load = useSpacesStore((state) => state.load);
  const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
  const setActiveSpace = useMobileNavigation((state) => state.setActiveSpace);
  const [view, setView] = useState<ChatsViewMode>("channels");
  const counts = useShellAttentionCounts();
  const [joinOpen, setJoinOpen] = useState(false);

  const activeSpace = spaces.find((space) => space.id === activeSpaceId) ?? spaces[0];

  useEffect(() => {
    if (activeSpace && activeSpace.id !== activeSpaceId) {
      // All tab roots mount together. Resolving the default Space must not change tabs.
      setActiveSpace(activeSpace.id, false);
    }
  }, [activeSpace, activeSpaceId, setActiveSpace]);

  if (view === "channels" && ready && !spaces.length && !error)
    return (
      <StackPage className="flex flex-col">
        <LargeTitleHeader
          title="Chats"
          actions={
            <>
              <ChatsViewToggle value={view} onChange={setView} />
              <IconButton label="Join with an invite" onClick={() => setJoinOpen(true)}>
                <Link2 />
              </IconButton>
            </>
          }
        />
        <div className="min-h-0 flex-1">
          <SpaceInvitations />
          <NoSpaces />
        </div>
        <JoinWithInviteDialog open={joinOpen} onOpenChange={setJoinOpen} />
      </StackPage>
    );

  if (view === "channels" && !spaces.length && (!ready || error)) {
    return (
      <StackPage>
        <LargeTitleHeader title="Chats" />
        {error ? (
          <ErrorState
            inline
            title="Spaces couldn’t load"
            line={error}
            action={{
              label: "Try again",
              variant: "secondary",
              onClick: () => void load({ force: true }).catch(() => undefined),
            }}
          />
        ) : (
          <PaneLoading label="Loading Spaces" inline />
        )}
      </StackPage>
    );
  }

  return (
    <StackPage className="flex min-h-0 flex-col pt-(--inset-top)">
      <Surface tone="sidebar" className="flex min-h-0 flex-1 flex-col overflow-hidden">
        <ModeSidebarHeader
          spaceId={activeSpace?.id ?? null}
          spaceSwitcher={
            <SpaceSwitcher
              isolated
              counts={{ bySpace: counts.bySpace, total: 0 }}
              value={activeSpace?.id}
              onSelect={(id) => {
                if (id) {
                  setActiveSpace(id);
                  setView("channels");
                }
              }}
            />
          }
          trailing={<ChatsViewToggle value={view} onChange={setView} />}
        />
        {view === "dms" ? (
          <DirectMessagesSidebar spaceId={activeSpace?.id ?? null} route="" open={shellOpenRoute} />
        ) : (
          activeSpace && (
            <SpaceSidebarLayout heading={null} places={null}>
              <SpaceSections
                key={activeSpace.id}
                space={activeSpace}
                route=""
                open={shellOpenRoute}
              />
            </SpaceSidebarLayout>
          )
        )}
      </Surface>
    </StackPage>
  );
}
