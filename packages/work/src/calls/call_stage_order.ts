import { useEffect, useRef, useState } from "react";
import type { CallPerson, CallVideo } from "./call_types";

export const STRIP_SEEN = 3;

export function featured(people: CallPerson[], pinned: string | null): CallVideo | undefined {
  const pick = people.find((person) => person.id === pinned);
  const screen = people.find((person) => !person.self && person.screen);
  return (
    pick?.screen ??
    pick?.camera ??
    screen?.screen ??
    people.find((person) => !person.self && person.camera)?.camera ??
    people.find((person) => person.self)?.camera
  );
}

export function useStableOrder(people: CallPerson[], focused: boolean): CallPerson[] {
  const [order, setOrder] = useState<string[]>([]);
  const before = useRef(new Set<string>());
  const ids = people.map((person) => person.id).join(",");
  const active = people
    .filter((person) => person.speaking || person.hand)
    .map((person) => person.id)
    .join(",");
  const self = people.find((person) => person.self)?.id;
  useEffect(() => {
    const present = new Set(ids ? ids.split(",") : []);
    const now = new Set(active ? active.split(",") : []);
    const rose = [...now].filter((id) => !before.current.has(id));
    before.current = now;
    setOrder((current) => {
      const next = current.filter((id) => present.has(id));
      for (const id of present) if (!next.includes(id)) next.push(id);
      if (self) {
        const at = next.indexOf(self);
        if (at > 0) next.unshift(...next.splice(at, 1));
      }
      if (focused)
        for (const id of rose) {
          const at = next.indexOf(id);
          if (at >= STRIP_SEEN) next.splice(self ? 1 : 0, 0, ...next.splice(at, 1));
        }
      return next.length === current.length && next.every((id, index) => id === current[index])
        ? current
        : next;
    });
  }, [ids, active, self, focused]);
  const place = new Map(order.map((id, index) => [id, index]));
  return [...people].sort(
    (a, b) =>
      (place.get(a.id) ?? Number.MAX_SAFE_INTEGER) - (place.get(b.id) ?? Number.MAX_SAFE_INTEGER),
  );
}

/** What fills the stage: someone picked, a screen being watched, or the offer to watch one. */
export interface StageFocus {
  kind: "person" | "screen" | "offer";
  person: CallPerson;
}

/** Who goes where on a call's stage. `sharerId` is whose screen to show when several share one. */
export function useCallStage(
  everyone: CallPerson[],
  pinned: string | null,
  sharerId: string | null,
) {
  const picked = everyone.find((person) => person.id === pinned);
  const sharers = everyone.filter((person) => !person.self && person.sharing);
  const sharer = sharers.find((person) => person.id === sharerId) ?? sharers[0];
  const people = useStableOrder(everyone, Boolean(picked || sharer));
  let focus: StageFocus | undefined;
  if (picked) focus = { kind: "person", person: picked };
  else if (sharer)
    focus = { kind: sharer.watching && sharer.screen ? "screen" : "offer", person: sharer };
  const own = people.find((person) => person.self);
  // In a call of two, the other person has the stage and your own tile sits in its corner.
  const corner = !focus && people.length === 2 ? own : undefined;
  const rest = people.filter((person) => person !== picked && person !== corner);
  return { people, sharers, sharer, focus, corner, rest };
}
