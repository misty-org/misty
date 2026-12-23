import type { HostStreamHandlers } from "@misty/work/host/host_connection";
import { setHostTransport, type HostTransport } from "@misty/work/host/host_requests";

// Joins the invented computers of several features, because an app has one way to reach computers.
// Delete this file with the samples when the real client lands.

const samples: { start: string; transport: HostTransport }[] = [];
const answering = (op: string) => {
  const [found] = samples.filter(({ start }) => op.startsWith(start)).sort((a, b) => b.start.length - a.start.length);
  if (!found) throw new Error(`The samples can’t answer ${op}.`);
  return found.transport;
};
const joined: HostTransport = {
  request: async <T>(computerId: string, op: string, args?: Record<string, unknown>) => answering(op).request<T>(computerId, op, args),
  stream: async <Initial, Event>(computerId: string, op: string, args: Record<string, unknown>, handlers: HostStreamHandlers<Event>) =>
    answering(op).stream<Initial, Event>(computerId, op, args, handlers),
};

/**
 * Adds what answers every operation whose name starts with `start`. The longest start wins, so "" takes what is left.
 * Only the first call says how computers are reached. `store.ts` makes it as Misty starts, so a real transport that is
 * set after that replaces all samples, also those that load later.
 */
export function addSamples(start: string, transport: HostTransport) {
  if (!samples.length) setHostTransport(() => joined);
  samples.push({ start, transport });
}
