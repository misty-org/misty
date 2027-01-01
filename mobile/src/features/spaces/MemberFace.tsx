import { Face } from "@/features/spaces/chats/Face";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { usePicture } from "@/state/peoplePictures";
import { useChats } from "@/state/chatStore";

/** The face of someone a Space knows by ID, also of someone who isn't in it yet. */
export function MemberFace({ id, name, version }: { id: string; name: string; /** Which picture of theirs is the latest, for someone who isn't in it. */ version?: number }) {
  const person = useChats((state) => state.people.find((item) => item.id === id));
  const picture = usePicture(id, person ? undefined : version || undefined);
  return person ? <Face person={person} size="sm" presence /> : <PersonAvatar id={id} name={name} size="sm" picture={picture} />;
}
