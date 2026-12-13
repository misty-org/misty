import { notify } from "@misty/ui";
import {
  onRealtimeMessage,
  onRealtimeOpen,
  sendRealtimeMessage,
  useVoicePresence,
} from "@/features/spaces";
import { useCallStore, voiceRoom, type ActiveCall } from "./call_store";
import { checkCallRoom } from "./call_room";
import { useSignedInAccount } from "@/shared/lib/signed_in_account";

const JOIN_WAIT_MS = 5_000;

export interface VoiceChannel {
  spaceId: string;
  channelId: string;
  name: string;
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
    const listed = () => useVoicePresence.getState().bySpace[spaceId]?.[channelId] ?? [];
    const finish = (error?: Error) => {
      window.clearTimeout(timer);
      stop();
      pending.full = undefined;
      if (error) reject(error);
      else resolve();
    };
    const stop = useVoicePresence.subscribe(() => {
      if (listed().includes(userId)) finish();
    });
    pending.full = () => finish(new Error("This channel is full."));
    const timer = window.setTimeout(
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
    sendRealtimeMessage({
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
      sendRealtimeMessage({ type: "voice", space_id: channel.spaceId, channel_id: "" });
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
    notify(
      message === "Leave the call you’re in first." ? { message } : { message, tone: "error" },
    );
  }
}

onRealtimeMessage("voice.full", (message) => {
  const waiting = pendingFor(message.space_id, message.channel_id);
  for (const pending of waiting) pending.full?.();
  if (waiting.length) return;
  const place = isVoice(useCallStore.getState().active);
  if (!place || place.spaceId !== message.space_id || place.channelId !== message.channel_id)
    return;
  if (useCallStore.getState().active?.state === "live") return;
  useCallStore.getState().leave();
  notify({ message: "This channel is full, so you left it." });
});

useCallStore.subscribe((state, previous) => {
  const left = isVoice(previous.active);
  if (!left || isVoice(state.active) === left) return;
  sendRealtimeMessage({ type: "voice", space_id: left.spaceId, channel_id: "" });
});

onRealtimeOpen(() => {
  const place = isVoice(useCallStore.getState().active);
  if (!place) return;
  sendRealtimeMessage({ type: "voice", space_id: place.spaceId, channel_id: place.channelId });
});

export function useActiveVoiceChannel(): VoiceChannel | undefined {
  const place = useCallStore((state) => isVoice(state.active));
  return place
    ? { spaceId: place.spaceId, channelId: place.channelId, name: place.name }
    : undefined;
}

export const useCallSpeaking = () => useCallStore((state) => state.speaking);

export const callsForApps = {
  current() {
    const state = useCallStore.getState();
    const place = isVoice(state.active);
    return place
      ? {
          spaceId: place.spaceId,
          channelId: place.channelId,
          micOn: Boolean(state.mic?.on),
          live: state.active?.state === "live",
          deafened: Boolean(state.audio?.deafened),
        }
      : null;
  },
  subscribe(listener: () => void) {
    return useCallStore.subscribe(listener);
  },
  async join(
    channel: { spaceId: string; channelId: string; name: string },
    options?: { muted?: boolean },
  ) {
    const userId = useSignedInAccount.getState().userId;
    if (!userId) throw new Error("Sign in to join a voice channel.");
    await enterVoiceChannel(channel, userId, { muted: options?.muted ?? true });
  },
  leave() {
    if (isVoice(useCallStore.getState().active)) useCallStore.getState().leave();
  },
  setMuted(muted: boolean) {
    useCallStore.getState().mic?.set(!muted);
  },
};
