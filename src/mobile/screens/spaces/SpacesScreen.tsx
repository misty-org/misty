import { useEffect, useState } from "react";
import { Link2 } from "lucide-react";
import {
  ErrorState,
  IconButton,
  LargeTitleHeader,
  PaneFrame,
  PaneLoading,
  SafeArea,
  StackPage,
  Surface,
} from "@misty/ui";
import { NoSpaces, SpaceInvitations, SpaceRailNav, useSpacesStore } from "@/features/spaces";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { JoinWithInviteDialog } from "./SpaceDialogs";
import { SpaceScreen } from "./SpaceScreen";

export function SpacesScreen() {
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const error = useSpacesStore((state) => state.error);
  const load = useSpacesStore((state) => state.load);
  const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
  const setActiveSpace = useMobileNavigation((state) => state.setActiveSpace);
  const [joinOpen, setJoinOpen] = useState(false);

  const activeSpace = spaces.find((space) => space.id === activeSpaceId) ?? spaces[0];

  useEffect(() => {
    if (activeSpace && activeSpace.id !== activeSpaceId) {
      setActiveSpace(activeSpace.id);
    }
  }, [activeSpace, activeSpaceId, setActiveSpace]);

  if (ready && !spaces.length && !error)
    return (
      <StackPage className="flex flex-col">
        <LargeTitleHeader
          title="Spaces"
          actions={
            <IconButton label="Join with an invite" onClick={() => setJoinOpen(true)}>
              <Link2 />
            </IconButton>
          }
        />
        <div className="min-h-0 flex-1">
          <SpaceInvitations />
          <NoSpaces />
        </div>
        <JoinWithInviteDialog open={joinOpen} onOpenChange={setJoinOpen} />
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
    <Surface tone="chrome" className="h-full w-full">
      <SafeArea className="flex h-full min-h-0 w-full overflow-hidden">
        <div className="flex h-full shrink-0 flex-col items-center">
          <div className="min-h-0 flex-1">
            <SpaceRailNav side="left" />
          </div>
          <div className="pb-[calc(var(--inset-bottom)+var(--spacing)*2)]">
            <IconButton label="Join with an invite" onClick={() => setJoinOpen(true)}>
              <Link2 />
            </IconButton>
          </div>
        </div>
        <PaneFrame
          className={[
            "h-full min-w-0 flex-1",
            "[--pane-edge:var(--color-charcoal-border)] [--pane-seam-color:transparent]",
            "[--pane-seam-top:calc(var(--spacing)*1.5)] [--pane-seam-bottom:0px]",
            "[--pane-seam-left:var(--hairline)] [--pane-seam-right:0px]",
            "[--pane-corner-top-left:calc(var(--pane-radius,0.75rem)+var(--pane-seam-top,0px))]",
            "[--pane-corner-bottom-left:0px]",
            "[--pane-corner-top-right:0px] [--pane-corner-bottom-right:0px]",
          ].join(" ")}
        >
          <div className="flex h-full min-h-0 flex-col overflow-hidden">
            <SpaceInvitations />
            <div className="min-h-0 flex-1 overflow-hidden">
              {activeSpace ? (
                <SpaceScreen spaceId={activeSpace.id} onJoinInvite={() => setJoinOpen(true)} />
              ) : null}
            </div>
          </div>
        </PaneFrame>
      </SafeArea>
      <JoinWithInviteDialog open={joinOpen} onOpenChange={setJoinOpen} />
    </Surface>
  );
}
