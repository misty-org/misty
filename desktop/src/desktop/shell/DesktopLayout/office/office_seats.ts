import { officeSeats } from "@misty/ui";

export interface IdleAgent {
  id: string;
  /** When it last did something, in milliseconds since 1970. */
  idleSince: number;
}

export type Seats = readonly (string | null)[];

/**
 * Who sits where in the lounge. Everyone keeps the seat they have. A newcomer takes a free seat, and when
 * there is none, the seat of whoever has been idle longest, who goes home. So nobody else ever moves, and
 * the lounge holds those that were idle most recently.
 */
export function seatLounge(before: Seats, idle: readonly IdleAgent[], count = officeSeats): Seats {
  const since = new Map(idle.map((agent) => [agent.id, agent.idleSince]));
  const seats = Array.from({ length: count }, (_, index) => {
    const id = before[index];
    return id && since.has(id) && before.indexOf(id) === index ? id : null;
  });
  const newcomers = idle
    .filter((agent) => !seats.includes(agent.id))
    .sort((a, b) => b.idleSince - a.idleSince || a.id.localeCompare(b.id));
  for (const { id, idleSince } of newcomers) {
    const free = seats.indexOf(null);
    if (free >= 0) {
      seats[free] = id;
      continue;
    }
    let oldest = 0;
    for (let index = 1; index < seats.length; index += 1)
      if (since.get(seats[index]!)! < since.get(seats[oldest]!)!) oldest = index;
    // The newcomers come in order, so nobody after this one was idle more recently either.
    if (since.get(seats[oldest]!)! >= idleSince) break;
    seats[oldest] = id;
  }
  const same = seats.length === before.length && seats.every((id, index) => id === before[index]);
  return same ? before : seats;
}
