import type { SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { useCallback, useMemo } from "react";
import { me, useChats } from "@/model/chat_store";
import type { Person } from "@/model/chat_types";

/** Someone in a Space, from their ID. Whoever left it is still someone. */
export function usePersonOf() {
  const people = useChats((state) => state.people);
  return useCallback((id: string): Person => people.find((person) => person.id === id) ?? { id, name: "Someone", presence: "offline" }, [people]);
}

/** Who joined a workspace, whoever is there now first. */
export function useJoined(workspace?: Pick<SharedWorkspace, "members" | "online">): Person[] {
  const personOf = usePersonOf();
  return useMemo(() => {
    const here = (id: string) => (workspace?.online.includes(id) ? 0 : 1);
    return [...(workspace?.members ?? [])].sort((a, b) => here(a.user_id) - here(b.user_id)).map((member) => personOf(member.user_id));
  }, [personOf, workspace]);
}

export const nameTo = (person: Person) => (person.id === me ? "You" : person.name);
