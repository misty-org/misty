import { roomPeople, sameRoomPeople, type RoomPerson } from "@misty/work/realtime/room_people";
import { useEffect, useState } from "react";
import type { Awareness } from "y-protocols/awareness";

export type { RoomPerson };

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
        const next = roomPeople(awareness.getStates(), awareness.clientID, me);
        return sameRoomPeople(current, next) ? current : next;
      });
    update();
    awareness.on("change", update);
    return () => awareness.off("change", update);
  }, [awareness, me]);
  return people;
}
