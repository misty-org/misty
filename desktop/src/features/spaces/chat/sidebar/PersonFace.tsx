import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/memberPictures";
import { useAccountPresence } from "@/shared/lib/accountPresence";
import { PresenceFace } from "@misty-ui/desktop";

export interface ChatPerson {
  user_id: string;
  username: string;
  avatar_version: number;
}

export function PersonFace({
  person,
  size = "default",
}: {
  person: ChatPerson;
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
