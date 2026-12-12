import { useEffect } from "react";
import { ErrorState, LargeTitleHeader, PaneLoading, Separator, StackPage } from "@misty/ui";
import { NoSpaces, useSpacesStore } from "@/features/spaces";
import { SpaceInvitations } from "@/layouts/DesktopLayout/SpaceInvitations";
import { SpaceRailNav } from "@/layouts/DesktopLayout/SpaceRailNav";
import { useMobileNavigation } from "@/layouts/MobileLayout/mobile_navigation";
import { SpaceScreen } from "./SpaceScreen";

export function SpacesScreen() {
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const error = useSpacesStore((state) => state.error);
  const load = useSpacesStore((state) => state.load);
  const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
  const setActiveSpace = useMobileNavigation((state) => state.setActiveSpace);

  const activeSpace = spaces.find((space) => space.id === activeSpaceId) ?? spaces[0];

  useEffect(() => {
    if (activeSpace && activeSpace.id !== activeSpaceId) {
      setActiveSpace(activeSpace.id);
    }
  }, [activeSpace, activeSpaceId, setActiveSpace]);

  if (ready && !spaces.length && !error)
    return (
      <StackPage className="flex flex-col">
        <LargeTitleHeader title="Spaces" />
        <div className="min-h-0 flex-1">
          <SpaceInvitations />
          <NoSpaces />
        </div>
      </StackPage>
    );

  if (!spaces.length) {
    return (
      <StackPage>
        <LargeTitleHeader title="Spaces" />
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
    <div className="flex h-full min-h-0 w-full overflow-hidden">
      <div className="flex h-full shrink-0">
        <SpaceRailNav side="left" />
      </div>
      <Separator orientation="vertical" />
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <SpaceInvitations />
        <div className="min-h-0 flex-1 overflow-hidden">
          {activeSpace ? <SpaceScreen spaceId={activeSpace.id} /> : null}
        </div>
      </div>
    </div>
  );
}
