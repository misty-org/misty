import { spaceCan } from "@misty/work/spaces/space_rights";
import { useChats } from "@/model/chat_store";
import type { LibraryFile } from "@/model/library_types";
import { useSpaces } from "@/model/space_store";
import { useAccount } from "@/model/account_store";

/** What this person may do in a Space's Library. The server checks it again. */
export function useLibraryRights(spaceId: string | undefined) {
  const space = useSpaces((state) => (spaceId ? state.records?.[spaceId]?.space : undefined));
  const mine = useAccount((state) => state.account?.id);
  const manages = spaceCan(space, "artifacts.manage");
  return {
    canWrite: spaceCan(space, "artifacts.write"),
    /** Whether they may delete a file or its versions. */
    canDelete: (file: LibraryFile) => manages || (Boolean(mine) && file.createdBy === mine),
  };
}

/** What someone is called in the Library, and "You" for the person themselves. */
export function useNamed(id: string | undefined) {
  const mine = useAccount((state) => state.account?.id);
  const name = useChats((state) => state.people.find((person) => person.id === id)?.name);
  return id && id === mine ? "You" : name;
}
