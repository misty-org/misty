/** Someone, or an agent, who has the same file open. */
export interface RoomPerson {
  key: string;
  name: string;
  color: string;
  userId?: string;
  agentId?: string;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);
const record = (value: unknown) =>
  typeof value === "object" && value ? (value as Record<string, unknown>) : null;

function personOf(clientId: number, state: Record<string, unknown>): RoomPerson | null {
  const user = record(state.user);
  // The server writes who it is, so nobody can say they are someone else.
  const identity = record(state.misty);
  const identityAgent = record(identity?.agent);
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

/** Who else is in a room, each person once however many windows they have open. */
export function roomPeople(
  states: Iterable<readonly [number, unknown]>,
  mine: number,
  me?: string,
): RoomPerson[] {
  const seen = new Map<string, RoomPerson>();
  for (const [clientId, state] of states) {
    if (clientId === mine || !record(state)) continue;
    const person = personOf(clientId, state as Record<string, unknown>);
    if (!person || (me && person.userId === me) || seen.has(person.key)) continue;
    seen.set(person.key, person);
  }
  return [...seen.values()];
}

export const sameRoomPeople = (left: readonly RoomPerson[], right: readonly RoomPerson[]) =>
  left.length === right.length &&
  left.every(
    (person, index) => person.key === right[index]?.key && person.name === right[index]?.name,
  );
