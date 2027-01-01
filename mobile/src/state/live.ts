import { createHostConnection, hostMessageTypes, type HostStreamHandlers } from "@misty/agent-kit/host/hostConnection";
import { setHostTransport, type HostTransport } from "@misty/agent-kit/host/hostRequests";
import { Refused } from "@misty/agent-kit/host/refused";
import { createLiveConnection, type LiveSocket, type LiveState } from "@misty/live/realtime/liveConnection";
import type { SpaceEvent } from "@misty/live/realtime/liveTypes";
import { AppState } from "react-native";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useAccount } from "./accountStore";
import { keptOnPhone } from "./kept";
import { currentApiBase, server, ServerError, signHostProof } from "./server";

/** The last event this phone has read, by account, so it can catch up after it slept or was closed. */
const useRead = create(persist(() => ({ byAccount: {} as Record<string, number> }), { name: "live", storage: keptOnPhone("phone") }));

const accountKey = () => {
  const { account, server: address } = useAccount.getState();
  return account ? `${address} ${account.id}` : "";
};

/** Kept here at once, and on the phone a moment later: a replay can bring hundreds of events. */
let read = { key: "", id: 0 };
let keeping: ReturnType<typeof setTimeout> | undefined;
const readUpTo = () => {
  const key = accountKey();
  if (read.key !== key) read = { key, id: useRead.getState().byAccount[key] ?? 0 };
  return read.id;
};
function keepRead(id: number) {
  read = { key: accountKey(), id };
  keeping ??= setTimeout(() => {
    keeping = undefined;
    if (read.key) useRead.setState(({ byAccount }) => ({ byAccount: { ...byAccount, [read.key]: read.id } }));
  }, 1000);
}

const listenersOf = <Args extends unknown[]>() => {
  const all = new Set<(...args: Args) => void>();
  return {
    tell: (...args: Args) => all.forEach((listener) => listener(...args)),
    listen: (listener: (...args: Args) => void) => {
      all.add(listener);
      return () => void all.delete(listener);
    },
  };
};
const events = listenersOf<[event: SpaceEvent, replayed: boolean]>();
const missed = listenersOf<[]>();
const messages = listenersOf<[message: Record<string, unknown>]>();
const opened = listenersOf<[]>();
const lost = listenersOf<[]>();

/** Something that happened in a Space. `replayed` is true for what happened while nobody listened. */
export const onSpaceEvent = events.listen;
/** More was missed than the server keeps, so everything shown has to be read again. */
export const onMissedEvents = missed.listen;
/** Everything else that comes live, such as who is typing. */
export const onLiveMessage = messages.listen;
export const onLiveOpen = opened.listen;
export const onLiveLost = lost.listen;

/** Whether this phone hears from the server right now. */
export const useLive = create<{ state: LiveState }>(() => ({ state: "off" }));

const forComputers = new Set<unknown>(hostMessageTypes);
const computers = createHostConnection({ send: (message) => connection.send(message), sign: signHostProof });

const connection = createLiveConnection(
  {
    base: currentApiBase,
    ticket: async (after) => {
      const { ticket } = await server<{ ticket: string }>("/realtime/tickets", { method: "POST", body: JSON.stringify({ after }) });
      return ticket;
    },
    open: (url) => new WebSocket(url) as unknown as LiveSocket,
    cursor: { read: readUpTo, keep: keepRead },
    waitAfter: (reason) => (reason instanceof ServerError && reason.status === 429 ? 30_000 : 0),
  },
  {
    onState: (state) => {
      useLive.setState({ state });
      if (state === "connected") {
        sendViewing();
        opened.tell();
      }
    },
    onEvent: events.tell,
    onMissed: missed.tell,
    onMessage: (message) => (forComputers.has(message.type) ? computers.receive(message) : messages.tell(message)),
    onLost: () => {
      computers.disconnect(useAccount.getState().account ? "disconnected" : "signed_out");
      lost.tell();
    },
  },
);

/** Says something to the server now. Answers false while there is no connection. */
export const sendLive = (message: Record<string, unknown>) => connection.send(message);

/** What this person has open, which others in the Space can see. */
export type Viewing = { spaceId: string; place: "channel" | "team" | "project" | "file" | "hub"; itemId?: string };
let viewing: { by: symbol; what: Viewing }[] = [];

function sendViewing() {
  const top = viewing.at(-1)?.what;
  connection.send({ type: "activity", idle: AppState.currentState !== "active" });
  connection.send({
    type: "viewing",
    space_id: top?.spaceId ?? "",
    active: AppState.currentState === "active",
    ...(top ? { place: top.place, item_id: top.itemId ?? "" } : {}),
  });
}

/** Tells the Space what is open here until the answer is called. The page opened last counts. */
export function showViewing(what: Viewing) {
  const by = Symbol();
  viewing = [...viewing, { by, what }];
  sendViewing();
  return () => {
    viewing = viewing.filter((item) => item.by !== by);
    sendViewing();
  };
}

/** Waits for a connection that is on its way, but not for one that keeps failing. */
const connected = () =>
  new Promise<void>((resolve, reject) => {
    const refuse = () => reject(new Refused("Misty is not connected to the server right now.", "unavailable"));
    const { state } = useLive.getState();
    if (state === "connected") return resolve();
    if (state === "off") return refuse();
    connection.wake();
    const stop = useLive.subscribe((next) => {
      if (next.state === "connecting") return;
      done();
      if (next.state === "connected") resolve();
      else refuse();
    });
    const late = setTimeout(() => {
      done();
      refuse();
    }, 12_000);
    const done = () => {
      clearTimeout(late);
      stop();
    };
  });

/** How this phone reaches the owner's computers: over the live connection, which it waits for after the app comes back. */
export const phoneHostTransport: HostTransport = {
  request: async <T>(computerId: string, op: string, args: Record<string, unknown> = {}): Promise<T> => {
    await connected();
    return computers.request<T>(computerId, op, args).catch((reason: unknown) => {
      if (reason instanceof Refused && reason.code === "two_factor_required")
        throw new Refused("Turn on two-factor in Settings, under Security, to control your computers from here.", reason.code);
      throw reason;
    });
  },
  stream: async <First, Event>(computerId: string, op: string, args: Record<string, unknown>, handlers: HostStreamHandlers<Event>) => {
    await connected();
    return computers.stream<First, Event>(computerId, op, args, handlers);
  },
};
setHostTransport(() => phoneHostTransport);

/** Stays connected until the answer is called. iOS and Android cut it while the app is away. */
export function startLive() {
  connection.start();
  const watching = AppState.addEventListener("change", (state) => {
    if (state === "active") connection.wake();
    sendViewing();
  });
  return () => {
    watching.remove();
    connection.stop();
  };
}
