import { useEffect, useState } from "react";
import type { Awareness } from "y-protocols/awareness";

export interface RoomPerson {
  key: string;
  name: string;
  color: string;
  userId?: string;
  agentId?: string;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

function personOf(clientId: number, state: Record<string, unknown>): RoomPerson | null {
  const user =
    typeof state.user === "object" && state.user ? (state.user as Record<string, unknown>) : null;
  const identity =
    typeof state.misty === "object" && state.misty
      ? (state.misty as Record<string, unknown>)
      : null;
  const identityAgent =
    identity && typeof identity.agent === "object" && identity.agent
      ? (identity.agent as Record<string, unknown>)
      : null;
  const agentId = text(state.agent) ?? text(identityAgent?.id);
  const userId = agentId ? undefined : (text(identity?.user_id) ?? text(identity?.id));
  const name = text(user?.name) ?? text(identityAgent?.name) ?? text(identity?.name);
  if (!name) return null;
  return {
    key: agentId ? `agent:${agentId}` : userId ? `user:${userId}` : `client:${clientId}`,
    name,
    color: text(user?.color) ?? "",
    ...(userId ? { userId } : {}),
    ...(agentId ? { agentId } : {}),
  };
}

function read(awareness: Awareness, me: string | undefined): RoomPerson[] {
  const seen = new Map<string, RoomPerson>();
  for (const [clientId, state] of awareness.getStates()) {
    if (clientId === awareness.clientID) continue;
    const person = personOf(clientId, state as Record<string, unknown>);
    if (!person || (me && person.userId === me) || seen.has(person.key)) continue;
    seen.set(person.key, person);
  }
  return [...seen.values()];
}

const same = (left: RoomPerson[], right: RoomPerson[]) =>
  left.length === right.length &&
  left.every(
    (person, index) => person.key === right[index]?.key && person.name === right[index]?.name,
  );

export function useRoomPresence(
  awareness: Awareness | null | undefined,
  me?: string,
): RoomPerson[] {
  const [people, setPeople] = useState<RoomPerson[]>([]);
  useEffect(() => {
    if (!awareness) {
      setPeople([]);
      return;
    }
    const update = () =>
      setPeople((current) => {
        const next = read(awareness, me);
        return same(current, next) ? current : next;
      });
    update();
    awareness.on("change", update);
    return () => awareness.off("change", update);
  }, [awareness, me]);
  return people;
}
