import { PresenceFace } from "@misty-ui/desktop";
import { useAccountPresence } from "@/shared/lib/accountPresence";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/memberPictures";

export function PersonFace(props: {
  id: string;
  name: string;
  pictureVersion?: number;
  portraitSlot?: number | null;
  outline?: string;
  me?: boolean;
  noPresence?: boolean;
}) {
  const picture = useMemberPicture(props.id, props.pictureVersion ?? 0, props.portraitSlot);
  const account = useAccountPresence((state) => state.byUser[props.id]);
  const face = (
    <ChatAvatar
      id={props.id}
      name={props.name}
      src={picture ?? undefined}
      outline={props.outline}
    />
  );
  if (props.noPresence) return face;
  return (
    <PresenceFace presence={account ?? (props.me ? "online" : "offline")}>{face}</PresenceFace>
  );
}
