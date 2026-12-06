import { useState } from "react";
import { Plus, UserPlus } from "lucide-react";
import { EmptyState, spaceIcons, type EmptyStateStarter } from "@misty/ui";
import { switchSpaceWindow } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { preferredDefaultSpace } from "@/features/spaces/routes/default_space";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { InviteDialog } from "@/features/spaces/settings/InviteDialog";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { spaceTasksPath } from "./tasks_route";

export function ProjectStarters(props: {
  spaceId: string;
  title: string;
  onNewProject: () => void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const [inviting, setInviting] = useState(false);
  const space = spaces.find((item) => item.id === props.spaceId);
  const personal = preferredDefaultSpace(spaces);
  const mayInvite = !!space && !space.is_default && spaceCan(space, "space.invite");
  const starters: EmptyStateStarter[] = [
    { label: "Start a project", icon: Plus, onClick: props.onNewProject },
    ...(mayInvite
      ? [{ label: "Invite people", icon: UserPlus, onClick: () => setInviting(true) }]
      : []),
    ...(personal && personal.id !== props.spaceId
      ? [
          {
            label: "Work in Personal",
            icon: spaceIcons.personal,
            onClick: () => {
              switchSpaceWindow(personal.id, true);
              requestOpenRoute(spaceTasksPath(personal.id));
            },
          },
        ]
      : []),
  ];
  return (
    <>
      {starters.length > 1 ? (
        <EmptyState title={props.title} starters={starters} />
      ) : (
        <EmptyState
          title={props.title}
          action={{ label: "New project", onClick: props.onNewProject }}
        />
      )}
      {mayInvite && space ? (
        <InviteDialog space={space} open={inviting} onOpenChange={setInviting} />
      ) : null}
    </>
  );
}
