import { create } from "zustand";

interface VoicePresenceState {
  /** The people in each voice channel, by Space and channel. */
  bySpace: Record<string, Record<string, string[]>>;
}

export type VoicePresence = {
  getState(): VoicePresenceState;
  subscribe(listener: () => void): () => void;
};

/** Who is in which voice channel, as the server tells it to anyone watching a Space. */
export function createVoicePresence(send: (message: Record<string, unknown>) => unknown) {
  const useVoicePresence = create<VoicePresenceState>(() => ({ bySpace: {} }));
  const watched = new Map<string, number>();
  let watchEpoch = 0;
  const ask = (spaceId: string) => send({ type: "voice.sync", space_id: spaceId });
  const clearVoicePresence = () => useVoicePresence.setState({ bySpace: {} });

  return {
    useVoicePresence,
    clearVoicePresence,
    watchVoicePresence(spaceId: string): () => void {
      const epoch = watchEpoch;
      watched.set(spaceId, (watched.get(spaceId) ?? 0) + 1);
      ask(spaceId);
      let stopped = false;
      return () => {
        if (stopped || epoch !== watchEpoch) return;
        stopped = true;
        const count = (watched.get(spaceId) ?? 0) - 1;
        if (count > 0) watched.set(spaceId, count);
        else watched.delete(spaceId);
      };
    },
    resetVoicePresence() {
      watchEpoch += 1;
      watched.clear();
      clearVoicePresence();
    },
    /** Reads a "voice" message. */
    read(message: Record<string, unknown>) {
      const spaceId = typeof message.space_id === "string" ? message.space_id : "";
      if (!spaceId || !Array.isArray(message.channels)) return;
      useVoicePresence.setState((state) => {
        const previous = state.bySpace[spaceId] ?? {};
        const channels: Record<string, string[]> = {};
        let changed = false;
        let nextCount = 0;
        for (const entry of message.channels as unknown[]) {
          const channel = entry as { channel_id?: unknown; people?: unknown };
          if (typeof channel.channel_id !== "string" || !Array.isArray(channel.people)) continue;
          const nextPeople = channel.people
            .map((person) => (person as { user_id?: unknown }).user_id)
            .filter((id): id is string => typeof id === "string");
          const prevPeople = previous[channel.channel_id];
          if (
            prevPeople &&
            prevPeople.length === nextPeople.length &&
            prevPeople.every((id, index) => id === nextPeople[index])
          ) {
            channels[channel.channel_id] = prevPeople;
          } else {
            channels[channel.channel_id] = nextPeople;
            changed = true;
          }
          nextCount += 1;
        }
        if (!changed && nextCount === Object.keys(previous).length) return state;
        return {
          bySpace: { ...state.bySpace, [spaceId]: channels },
        };
      });
    },
    /** Asks again for everything being watched, once the connection is back. */
    resume() {
      for (const spaceId of watched.keys()) ask(spaceId);
    },
  };
}
