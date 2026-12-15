import { Avatar, AvatarFallback, MistyMark, SpaceRailItem, Text } from "@misty/ui";
import { useAuth } from "@/features/account";
import { switchSpaceWindow, useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { useWindowSpace, useSpacesStore } from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { SpaceSidebarLayout, useFocusedRoute } from "./SpaceNavigator";
import { PersonalPlaces, PersonalMessages } from "./PersonalNavigation";
import { openSidebarRoute } from "./space_navigation";
import { SidebarPlaces } from "./SidebarPlaces";

type Props = { side: "left" | "right"; onOpen(view: WorkspaceView): void };

export function HomeButton({ side, onOpen }: Props) {
  const personal = useSpacesStore((state) => state.spaces.find((space) => space.is_personal));
  const id = personal?.id ?? null;
  const home = useSpaceWindowStore((state) => state.identity.spaceId === id);
  const { user } = useAuth();
  const { friends, conversations } = useAccountDirectory(user?.id ?? "");
  const count = (conversations ?? []).reduce(
    (n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq),
    friends?.incoming.length ?? 0,
  );
  return (
    <SpaceRailItem
      label="Personal Home"
      dimWhenIdle={false}
      tooltipSide={side === "left" ? "right" : "left"}
      selected={home}
      count={count}
      onSelect={(event) => {
        if (!home) switchSpaceWindow(id);
        else openSidebarRoute("/home", onOpen, event);
      }}
    >
      <Avatar shape="tile" edge>
        <AvatarFallback className="bg-transparent">
          <MistyMark className="size-6" />
        </AvatarFallback>
      </Avatar>
    </SpaceRailItem>
  );
}

export function PersonalSidebar({ onOpen }: Pick<Props, "onOpen">) {
  const route = useFocusedRoute();
  const personal = useWindowSpace()?.is_personal;
  return (
    <SpaceSidebarLayout
      heading={
        <Text weight="semibold" size="page" className="pl-2">
          Home
        </Text>
      }
      conversationLabel="Personal conversations"
      places={
        <>
          {personal && <SidebarPlaces onOpen={onOpen} />}
          <PersonalPlaces route={route} onOpen={onOpen} personalSpace={personal} />
        </>
      }
    >
      <PersonalMessages route={route} onOpen={onOpen} />
    </SpaceSidebarLayout>
  );
}
