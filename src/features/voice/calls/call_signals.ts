import { RoomEvent, type RemoteParticipant, type Room } from "livekit-client";
import { callReactions } from "./call_reactions";

const topic = "misty.signals";
const encoder = new TextEncoder();
const decoder = new TextDecoder();

const allowed = new Set(callReactions.map((reaction) => reaction.emoji));
const REACTION_MS = 2400;
const REACTION_GAP_MS = 250;

type Signal =
  | { t: "hand"; up: boolean; at?: number }
  | { t: "deaf"; on: boolean }
  | { t: "react"; emoji: string }
  | { t: "lower" }
  | { t: "muted" };

function readSignal(value: unknown): Signal | null {
  if (!value || typeof value !== "object") return null;
  const m = value as Record<string, unknown>;
  if (m.t === "hand" && typeof m.up === "boolean")
    return {
      t: "hand",
      up: m.up,
      ...(typeof m.at === "number" && Number.isFinite(m.at) ? { at: m.at } : {}),
    };
  if (m.t === "deaf" && typeof m.on === "boolean") return { t: "deaf", on: m.on };
  if (m.t === "react" && typeof m.emoji === "string" && allowed.has(m.emoji))
    return { t: "react", emoji: m.emoji };
  if (m.t === "lower") return { t: "lower" };
  if (m.t === "muted") return { t: "muted" };
  return null;
}

export interface CallReaction {
  key: number;
  emoji: string;
}

export interface SignalsView {
  hands: ReadonlyMap<string, number>;
  deaf: ReadonlySet<string>;
  reactions: ReadonlyMap<string, CallReaction>;
}

export interface SignalEvents {
  changed(): void;
  lowered(): void;
  muted(): void;
}

export class CallSignals {
  private hands = new Map<string, number>();
  private deaf = new Set<string>();
  private reactions = new Map<string, CallReaction>();
  private lastReaction = new Map<string, number>();
  private timers = new Map<string, ReturnType<typeof setTimeout>>();
  private next = 0;
  private disposed = false;
  private view: SignalsView = {
    hands: this.hands,
    deaf: this.deaf,
    reactions: this.reactions,
  };

  constructor(
    private readonly room: Room,
    private readonly events: SignalEvents,
    private readonly mayModerate?: (identity: string) => boolean,
  ) {
    room.on(RoomEvent.DataReceived, this.received);
    room.on(RoomEvent.ParticipantConnected, this.joined);
    room.on(RoomEvent.ParticipantDisconnected, this.departed);
  }

  current = () => this.view;

  private moderates(identity: string) {
    return identity !== this.self && Boolean(this.mayModerate?.(identity));
  }

  private get self() {
    return this.room.localParticipant.identity;
  }

  setHand(up: boolean) {
    const signal: Signal = up ? { t: "hand", up, at: Date.now() } : { t: "hand", up };
    this.apply(this.self, signal);
    void this.send(signal);
  }

  setDeaf(on: boolean) {
    this.apply(this.self, { t: "deaf", on });
    void this.send({ t: "deaf", on });
  }

  react(emoji: string) {
    if (!allowed.has(emoji)) return;
    this.apply(this.self, { t: "react", emoji });
    void this.send({ t: "react", emoji });
  }

  lowerHandOf(identity: string) {
    void this.send({ t: "lower" }, [identity]);
  }

  tellMuted(identity: string) {
    void this.send({ t: "muted" }, [identity]);
  }

  dispose() {
    this.disposed = true;
    for (const timer of this.timers.values()) clearTimeout(timer);
    this.room.off(RoomEvent.DataReceived, this.received);
    this.room.off(RoomEvent.ParticipantConnected, this.joined);
    this.room.off(RoomEvent.ParticipantDisconnected, this.departed);
  }

  private publish() {
    this.view = {
      hands: new Map(this.hands),
      deaf: new Set(this.deaf),
      reactions: new Map(this.reactions),
    };
    this.events.changed();
  }

  private apply(identity: string, signal: Signal) {
    if (this.disposed) return;
    switch (signal.t) {
      case "hand":
        if (!signal.up) this.hands.delete(identity);
        else if (!this.hands.has(identity) || signal.at !== undefined)
          this.hands.set(identity, signal.at ?? Date.now());
        break;
      case "deaf":
        if (signal.on) this.deaf.add(identity);
        else this.deaf.delete(identity);
        break;
      case "lower":
        if (this.moderates(identity) && this.hands.has(this.self)) {
          this.setHand(false);
          this.events.lowered();
        }
        return;
      case "muted":
        if (this.moderates(identity)) this.events.muted();
        return;
      case "react": {
        const now = Date.now();
        if (now - (this.lastReaction.get(identity) ?? 0) < REACTION_GAP_MS) return;
        this.lastReaction.set(identity, now);
        this.reactions.set(identity, { key: this.next++, emoji: signal.emoji });
        clearTimeout(this.timers.get(identity));
        this.timers.set(
          identity,
          setTimeout(() => {
            this.timers.delete(identity);
            this.reactions.delete(identity);
            this.publish();
          }, REACTION_MS),
        );
        break;
      }
    }
    this.publish();
  }

  private async send(signal: Signal, to?: string[]) {
    try {
      await this.room.localParticipant.publishData(encoder.encode(JSON.stringify(signal)), {
        reliable: true,
        topic,
        ...(to ? { destinationIdentities: to } : {}),
      });
    } catch {}
  }

  private received = (
    payload: Uint8Array,
    participant?: RemoteParticipant,
    _kind?: unknown,
    received?: string,
  ) => {
    if (received !== topic || !participant || this.disposed) return;
    try {
      const signal = readSignal(JSON.parse(decoder.decode(payload)));
      if (signal) this.apply(participant.identity, signal);
    } catch {}
  };

  private joined = (participant: RemoteParticipant) => this.resend([participant.identity]);

  private resend(to?: string[]) {
    if (this.disposed) return;
    const raised = this.hands.get(this.self);
    if (raised !== undefined) void this.send({ t: "hand", up: true, at: raised }, to);
    if (this.deaf.has(this.self)) void this.send({ t: "deaf", on: true }, to);
  }

  private departed = (participant: RemoteParticipant) => {
    const identity = participant.identity;
    this.hands.delete(identity);
    this.deaf.delete(identity);
    this.reactions.delete(identity);
    this.lastReaction.delete(identity);
    clearTimeout(this.timers.get(identity));
    this.timers.delete(identity);
    this.publish();
  };
}
