import { useMemo } from "react";
import { Users } from "lucide-react";
import { ChannelWelcome, composerDockClass, Text } from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { channelAudience } from "@misty/work/spaces/channelAudience";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useMemberPicture } from "@/features/spaces/members/memberPictures";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { conversationName, directPeer } from "@/features/spaces/chat/sidebar/conversationGroups";
import { useGroupPicture } from "@/features/spaces/chat/sidebar/GroupSettingsDialog";
import { ChatAvatar } from "./ChatAvatar";
import { ChatMemberList } from "./ChatMemberList";

export function directClosedLine(conversation: SpaceConversation, name: string) {
  if (conversation.left_at) return `${conversation.left_name || name} left the Space`;
  return "You can't send messages here";
}

function DirectClosed(props: { line: string }) {
  return (
    <div className={composerDockClass}>
      <Text bare size="meta" tone="muted" wrap className="block py-3 text-center">
        {props.line}
      </Text>
    </div>
  );
}

export function useDirectChat(spaceId: string, conversation: SpaceConversation | undefined) {
  const { user } = useAuth();
  const audience = conversation ? channelAudience(conversation) : undefined;
  const direct =
    conversation && (audience === "direct" || audience === "group") ? conversation : null;
  const isGroup = audience === "group";
  const peerId =
    direct && !isGroup ? (directPeer(direct, user?.id)?.user_id ?? direct.left_user_id ?? "") : "";
  const member = useSpacesStore((state) =>
    state.membersBySpace[spaceId]?.find((item) => item.user_id === peerId),
  );
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const picture = useMemberPicture(
    peerId,
    member?.avatar_version ?? 0,
    member?.portrait_slot,
    spaceId,
    member?.space_avatar_version ?? 0,
  );
  const groupPicture = useGroupPicture(
    spaceId,
    isGroup && direct ? direct.id : "",
    isGroup && direct ? (direct.avatar_version ?? 0) : 0,
  );
  return useMemo(() => {
    if (!direct) return undefined;
    const name = conversationName(direct, user?.id);
    const readOnly = !(direct.permissions ?? []).includes("messages.write");
    const people = new Set(direct.participants.map((person) => person.user_id));
    const outline = avatarOutline(member?.avatar_decoration);
    const face = isGroup ? (
      groupPicture ? (
        <ChatAvatar id={direct.id} name={name} size="xs" src={groupPicture} />
      ) : (
        <Users className="text-muted" aria-hidden="true" />
      )
    ) : (
      <ChatAvatar
        id={peerId || direct.id}
        name={name}
        size="xs"
        src={picture ?? undefined}
        outline={outline}
      />
    );
    return {
      name,
      group: isGroup,
      readOnly,
      face,
      welcome: (
        <ChannelWelcome
          mark={
            isGroup ? (
              groupPicture ? (
                <ChatAvatar id={direct.id} name={name} size="xl" src={groupPicture} />
              ) : undefined
            ) : (
              <ChatAvatar
                id={peerId || direct.id}
                name={name}
                size="xl"
                src={picture ?? undefined}
                outline={outline}
              />
            )
          }
          icon={isGroup && !groupPicture ? Users : undefined}
          title={name}
          line="This is the start of the conversation."
        />
      ),
      members: space ? (
        <ChatMemberList
          space={space}
          spaceId={spaceId}
          currentUserId={user?.id}
          visibleTo={(person) => people.has(person.user_id)}
        />
      ) : undefined,
      footer: readOnly ? <DirectClosed line={directClosedLine(direct, name)} /> : undefined,
    };
  }, [
    direct,
    isGroup,
    user?.id,
    peerId,
    picture,
    groupPicture,
    member?.avatar_decoration,
    space,
    spaceId,
  ]);
}
