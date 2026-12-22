import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { PresenceFace } from "@misty/ui";
import type { SocialPerson } from "./social_api";

export function SocialFace({
  person,
  size = "default",
}: {
  person: SocialPerson;
  size?: "default" | "lg" | "sm" | "xs" | "xl";
}) {
  const url = useMemberPicture(person.user_id, person.avatar_version);
  const presence = useAccountPresence((state) => state.byUser[person.user_id]);
  const face = (
    <ChatAvatar id={person.user_id} name={person.username} src={url ?? undefined} size={size} />
  );
  return presence ? (
    <PresenceFace face={size} presence={presence}>
      {face}
    </PresenceFace>
  ) : (
    face
  );
}
