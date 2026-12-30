import { hostTransport } from "../host/host_requests";

/** The parts of Build that a computer's background program looks after by itself. */
export type BuildArea =
  "proof" | "fixes" | "chats" | "machines" | "sharing" | "swarms" | "triggers";

/** A question about Build. What each area understands is written beside its own types. */
export type BuildAsk = { ask: string } & Record<string, unknown>;

type AskHere = (area: BuildArea, ask: BuildAsk) => Promise<unknown>;

let here: AskHere | null = null;

/** The desktop app says how it reaches the background program of its own computer. A phone has none. */
export function setBuildHere(ask: AskHere): void {
  here = ask;
}

/**
 * Asks the computer a chat works on. `hostId` is that computer, and left out it is this one. The computer checks who
 * asks, and what others do there is refused by the server too.
 */
export async function askBuild<T>(
  area: BuildArea,
  ask: BuildAsk,
  hostId?: string | null,
): Promise<T> {
  if (hostId) return hostTransport().request<T>(hostId, "build.call", { area, ask });
  if (!here) throw new Error("Choose the computer this chat works on.");
  return (await here(area, ask)) as T;
}
