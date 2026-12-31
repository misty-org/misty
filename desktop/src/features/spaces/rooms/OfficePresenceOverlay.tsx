import type { OtPeer } from "@misty/runtime";
import { Surface } from "@misty-ui/desktop";
import { personColor } from "@/shared/lib/personTone";
import { RoomPresence } from "./RoomBar";
import type { RoomPerson } from "./roomPresence";

function toRoomPeople(peers: OtPeer[]): RoomPerson[] {
  const out: RoomPerson[] = [];
  for (const peer of peers) {
    const id = peer.identity?.agent?.id ?? peer.identity?.user_id ?? String(peer.clientId);
    const name = peer.identity?.agent?.name ?? peer.identity?.name ?? "Collaborator";
    out.push({
      key: `${peer.clientId}:${id}`,
      name,
      color: personColor(id),
      userId: peer.identity?.user_id ?? undefined,
      agentId: peer.identity?.agent?.id,
    });
  }
  return out;
}

export function OfficePresenceOverlay({ spaceId, peers }: { spaceId: string; peers: OtPeer[] }) {
  const people = toRoomPeople(peers);
  if (!people.length) return null;

  return (
    <div className="pointer-events-auto absolute top-2 right-3 z-40 flex items-center gap-2">
      <Surface tone="card" edge="hairline" radius="full" className="px-2 py-1">
        <RoomPresence spaceId={spaceId} people={people} />
      </Surface>
    </div>
  );
}
