import { callHome, peekCallHome } from "./callHome";
import { useCallStore, voiceRoom, type ActiveCall } from "./callStore";
import { checkCallRoom } from "./callRoom";

const JOIN_WAIT_MS = 5_000;

export interface VoiceChannel {
  spaceId: string;
  channelId: string;
  name: string;
  chatPath?: string;
}

const isVoice = (call: ActiveCall | null) =>
  call?.place.kind === "voice" ? call.place : undefined;

interface PendingJoin {
  spaceId: string;
  channelId: string;
  full?(): void;
}

const pendingJoins = new Set<PendingJoin>();
let joinAttempt = 0;

const pendingFor = (spaceId: unknown, channelId: unknown) =>
  [...pendingJoins].filter(
    (pending) => pending.spaceId === spaceId && pending.channelId === channelId,
  );

function joined(pending: PendingJoin, userId: string): Promise<void> {
  const { spaceId, channelId } = pending;
  return new Promise((resolve, reject) => {
    const { presence } = callHome();
    const listed = () => presence.getState().bySpace[spaceId]?.[channelId] ?? [];
    const finish = (error?: Error) => {
      clearTimeout(timer);
      stop();
      pending.full = undefined;
      if (error) reject(error);
      else resolve();
    };
    const stop = presence.subscribe(() => {
      if (listed().includes(userId)) finish();
    });
    pending.full = () => finish(new Error("This channel is full."));
    const timer = setTimeout(
      () =>
        finish(new Error("Couldn’t join the voice channel. Check your connection and try again.")),
      JOIN_WAIT_MS,
    );
    if (listed().includes(userId)) finish();
  });
}

class JoinSuperseded extends Error {}

async function enterVoiceChannel(
  channel: VoiceChannel,
  userId: string,
  start: { video?: boolean; muted?: boolean },
): Promise<void> {
  const store = useCallStore.getState();
  const current = isVoice(store.active);
  if (current?.spaceId === channel.spaceId && current.channelId === channel.channelId) return;
  if (store.active && !current) throw new Error("Leave the call you’re in first.");
  const attempt = ++joinAttempt;
  const pending: PendingJoin = { spaceId: channel.spaceId, channelId: channel.channelId };
  pendingJoins.add(pending);
  const room = voiceRoom(channel.spaceId, channel.channelId);
  const stillMine = () => {
    if (attempt !== joinAttempt) throw new JoinSuperseded();
  };
  let announcedVoice = false;
  try {
    // Check target room capacity & prefetch its LiveKit token BEFORE leaving any current call,
    // so switching to a full or unreachable channel never strands the user.
    const check = await checkCallRoom(room);
    stillMine();
    if (check.full) throw new Error("This channel is full.");
    if (check.limited) throw new Error("You’ve used this month’s call time.");
    if (current) store.leave();
    callHome().send({
      type: "voice",
      space_id: channel.spaceId,
      channel_id: channel.channelId,
    });
    announcedVoice = true;
    await joined(pending, userId);
    stillMine();
    const place = {
      kind: "voice" as const,
      spaceId: channel.spaceId,
      channelId: channel.channelId,
      name: channel.name,
      chatPath: channel.chatPath,
    };
    const prefetched =
      check.token && check.url
        ? { token: check.token, url: check.url, max_video_height: check.max_video_height }
        : undefined;
    useCallStore
      .getState()
      .join(place, room, start.video ?? false, start.muted ?? false, prefetched);
    if (useCallStore.getState().active?.room !== room)
      throw new Error("Leave the call you’re in first.");
  } catch (reason) {
    if (reason instanceof JoinSuperseded) return;
    if (announcedVoice && attempt === joinAttempt && !isVoice(useCallStore.getState().active))
      callHome().send({ type: "voice", space_id: channel.spaceId, channel_id: "" });
    throw reason instanceof Error ? reason : new Error("Couldn’t join the voice channel.");
  } finally {
    pendingJoins.delete(pending);
  }
}

export async function joinVoiceChannel(
  channel: VoiceChannel,
  userId: string,
  start: { video?: boolean; muted?: boolean } = {},
): Promise<void> {
  try {
    await enterVoiceChannel(channel, userId, start);
  } catch (reason) {
    const message = reason instanceof Error ? reason.message : "Couldn’t join the voice channel.";
    callHome().notify(
      message === "Leave the call you’re in first." ? { message } : { message, tone: "error" },
    );
  }
}

/** Reads a "voice.full" message: the channel took no more people. */
export function readVoiceFull(message: Record<string, unknown>) {
  const waiting = pendingFor(message.space_id, message.channel_id);
  for (const pending of waiting) pending.full?.();
  if (waiting.length) return;
  const place = isVoice(useCallStore.getState().active);
  if (!place || place.spaceId !== message.space_id || place.channelId !== message.channel_id)
    return;
  if (useCallStore.getState().active?.state === "live") return;
  useCallStore.getState().leave();
  callHome().notify({ message: "This channel is full, so you left it." });
}

useCallStore.subscribe((state, previous) => {
  const left = isVoice(previous.active);
  if (!left || isVoice(state.active) === left) return;
  peekCallHome()?.send({ type: "voice", space_id: left.spaceId, channel_id: "" });
});

/** Says again which voice channel this app is in, once the connection is back. */
export function resumeVoice() {
  const place = isVoice(useCallStore.getState().active);
  if (!place) return;
  callHome().send({ type: "voice", space_id: place.spaceId, channel_id: place.channelId });
}

export function useActiveVoiceChannel(): VoiceChannel | undefined {
  const place = useCallStore((state) => isVoice(state.active));
  return place
    ? { spaceId: place.spaceId, channelId: place.channelId, name: place.name }
    : undefined;
}

export const useCallSpeaking = () => useCallStore((state) => state.speaking);
