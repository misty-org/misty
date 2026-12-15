import { useEffect } from "react";
import { useAuth } from "@/features/account";
import { switchSpaceWindow } from "@/features/app-windows";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuTrigger,
  Text,
  Tooltip,
} from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import type { SpaceMember } from "@/features/spaces/api/dto/member_types";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { spaceNavigationName } from "@/features/spaces/routes/space_lifecycle";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceAvatar } from "@/features/spaces/components/SpaceAvatar";
import { useWindowSpace } from "./use_window_space";

export function SpaceBarMenu() {
  const space = useWindowSpace();
  const spaces = useSpacesStore((state) => state.spaces);
  if (!space) return null;
  const avatar = (item: typeof space) => (
    <SpaceAvatar space={item} className="size-5 rounded-sm" fallbackClassName="text-micro" />
  );
  return (
    <DropdownMenu>
      <MenuTrigger label="Switch Space" value={spaceNavigationName(space)} icon={avatar(space)} />
      <DropdownMenuContent side="top" align="start">
        {spaces.map((item) => (
          <MenuCheckItem
            key={item.id}
            checked={item.id === space.id}
            closeOnSelect
            icon={avatar(item)}
            label={spaceNavigationName(item)}
            onSelect={() => {
              if (item.id !== space.id) switchSpaceWindow(item.id);
            }}
          />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function SpacePresenceFace(props: { userId: string; member?: SpaceMember }) {
  const picture = useMemberPicture(props.userId, props.member?.avatar_version ?? 0, props.member?.portrait_slot);
  return (
    <span className="flex rounded-full ring-2 ring-charcoal-sidebar">
      <ChatAvatar
        id={props.userId}
        name={props.member?.name || "Member"}
        size="xs"
        src={picture ?? undefined}
        outline={avatarOutline(props.member?.avatar_decoration)}
      />
    </span>
  );
}

export function SpacePresence() {
  const space = useWindowSpace();
  const { user } = useAuth();
  const viewers = useSpacesStore((state) => (space ? state.presenceBySpace[space.id] : undefined));
  const members = useSpacesStore((state) => (space ? state.membersBySpace[space.id] : undefined));
  const others = (viewers ?? []).filter((viewer) => viewer.active && viewer.user_id !== user?.id);
  useEffect(() => {
    if (space && others.length && !members) void useSpacesStore.getState().loadMembers(space.id);
  }, [space, others.length, members]);
  if (!space || !others.length) return null;
  const names = others
    .map((viewer) => members?.find((member) => member.user_id === viewer.user_id)?.name)
    .filter(Boolean);
  return (
    <Tooltip content={names.length ? names.join(", ") : `In ${spaceNavigationName(space)}`}>
      <span
        aria-label={`${others.length} here`}
        className="flex h-8 items-center gap-1 px-2"
      >
        <span className="flex items-center -space-x-1.5">
          {others.slice(0, 5).map((viewer) => (
            <SpacePresenceFace
              key={viewer.user_id}
              userId={viewer.user_id}
              member={members?.find((member) => member.user_id === viewer.user_id)}
            />
          ))}
        </span>
        {others.length > 5 ? (
          <Text as="span" bare size="meta" tone="muted">
            +{others.length - 5}
          </Text>
        ) : null}
      </span>
    </Tooltip>
  );
}
