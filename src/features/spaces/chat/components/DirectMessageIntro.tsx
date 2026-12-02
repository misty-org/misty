import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { ChannelWelcome } from "@misty/ui";
import { ChatAvatar } from "./ChatAvatar";

interface DirectRecipient {
  userId: string;
  name: string;
}

export function DirectMessageIntro({
  spaceId,
  recipient,
}: {
  spaceId: string;
  recipient: DirectRecipient;
}) {
  const member = useSpacesStore((state) =>
    state.membersBySpace[spaceId]?.find((candidate) => candidate.user_id === recipient.userId),
  );
  const avatarUrl = useMemberPicture(recipient.userId, member?.avatar_version ?? 0);
  const outline = avatarOutline(member?.avatar_decoration);
  return (
    <ChannelWelcome
      mark={
        <ChatAvatar
          id={recipient.userId}
          name={recipient.name}
          src={avatarUrl || undefined}
          size="xl"
          outline={outline}
        />
      }
      title={recipient.name}
      line={`This is the beginning of your direct message history with ${recipient.name}.`}
    />
  );
}
