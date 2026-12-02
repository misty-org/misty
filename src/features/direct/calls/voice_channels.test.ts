import { renderHook, act } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const realtime = vi.hoisted(() => ({
  handlers: new Map<string, (message: Record<string, unknown>) => void>(),
  opens: [] as (() => void)[],
  sent: [] as Record<string, unknown>[],
}));

vi.mock("@/features/spaces", async () => {
  const { create } = await import("zustand");
  return {
    useVoicePresence: create<{ bySpace: Record<string, Record<string, string[]>> }>(() => ({
      bySpace: {},
    })),
    onRealtimeMessage: (type: string, listener: (message: Record<string, unknown>) => void) => {
      realtime.handlers.set(type, listener);
      return () => undefined;
    },
    onRealtimeOpen: (listener: () => void) => {
      realtime.opens.push(listener);
      return () => undefined;
    },
    sendRealtimeMessage: (message: Record<string, unknown>) => {
      realtime.sent.push(message);
      return true;
    },
  };
});

const keys = vi.hoisted(() => ({
  deviceCallKey: vi.fn(() => Promise.resolve({ keyId: "own-key", publicKey: "own-public" })),
  newCallKey: vi.fn(() => new Uint8Array(32).fill(7)),
  openCallKey: vi.fn((sealed: string) => Promise.resolve(new Uint8Array(32).fill(sealed.length))),
  sealCallKey: vi.fn((key: Uint8Array, publicKey: string) =>
    Promise.resolve(`sealed:${key[0]}:${publicKey}`),
  ),
  openRingKey: vi.fn(),
  sealForDm: vi.fn(),
}));
vi.mock("./call_keys", () => keys);

const room = vi.hoisted(() => ({
  checkCallRoom: vi.fn(() =>
    Promise.resolve<{ full: boolean; people?: string[] }>({ full: false, people: [] }),
  ),
}));
vi.mock("./call_room", () => room);

const support = vi.hoisted(() => ({ on: true }));
vi.mock("./call_support", () => ({ callEncryptionSupported: () => support.on }));

vi.mock("@/features/direct/api", () => ({ directAPI: { ringDm: vi.fn(() => Promise.resolve()) } }));
vi.mock("@/features/direct/direct_data", () => ({
  peekDm: () => undefined,
  dmPath: (dmId: string) => `/dm/${dmId}`,
}));

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { useVoicePresence } from "@/features/spaces";
import { useDirectAccount } from "@/features/direct/direct_account";
import { useCallSession } from "./call_session_store";
import { useCallStore, voiceRoom } from "./call_store";
import {
  callsForApps,
  joinVoiceChannel,
  useActiveVoiceChannel,
  useCallSpeaking,
} from "./voice_channels";

const general = { spaceId: "sp_1", channelId: "ch_1", name: "General" };
const lounge = { spaceId: "sp_1", channelId: "ch_2", name: "Lounge" };

const present = (channelId: string, people: string[]) =>
  useVoicePresence.setState({ bySpace: { sp_1: { [channelId]: people } } });

const sentOf = (type: string) => realtime.sent.filter((message) => message.type === type);

const listedOnceAsked = (channelId: string, people: string[]) =>
  vi.waitFor(() => {
    expect(sentOf("voice").some((message) => message.channel_id === channelId)).toBe(true);
    present(channelId, people);
  });

beforeEach(() => {
  support.on = true;
  room.checkCallRoom.mockReset().mockResolvedValue({ full: false, people: [] });
  keys.openCallKey.mockClear();
  keys.sealCallKey.mockClear();
  ui.notify.mockClear();
  useDirectAccount.setState({ userId: "ana" });
});

afterEach(() => {
  vi.useRealTimers();
  useCallStore.setState({ active: null, mic: null, audio: null, speaking: [] });
  useCallSession.setState({ controls: null });
  useVoicePresence.setState({ bySpace: {} });
  realtime.sent.length = 0;
});

it("joins an empty channel with a new key once the server lists the person in it", async () => {
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ana"]);
  await joining;
  expect(sentOf("voice")[0]).toEqual({
    type: "voice",
    space_id: "sp_1",
    channel_id: "ch_1",
    key_id: "own-key",
  });
  expect(room.checkCallRoom).toHaveBeenCalledWith(voiceRoom("sp_1", "ch_1"));
  const active = useCallStore.getState().active;
  expect(active?.place).toEqual({ kind: "voice", ...general });
  expect(active?.key[0]).toBe(7);
  expect(active?.muted).toBe(false);
  expect(sentOf("voice.key_request")).toHaveLength(0);
  expect(ui.notify).not.toHaveBeenCalled();
});

it("asks those already in the channel for its key and joins with the one they seal", async () => {
  room.checkCallRoom.mockResolvedValue({ full: false, people: ["ben", "ana"] });
  const joining = joinVoiceChannel(general, "ana", { video: true, muted: true });
  await listedOnceAsked("ch_1", ["ben", "ana"]);
  await vi.waitFor(() => expect(sentOf("voice.key_request")).toHaveLength(1));
  expect(sentOf("voice.key_request")[0]).toMatchObject({
    space_id: "sp_1",
    channel_id: "ch_1",
    key_id: "own-key",
    public_key: "own-public",
  });
  realtime.handlers.get("voice.key")!({ space_id: "sp_1", channel_id: "ch_2", sealed: "xx" });
  realtime.handlers.get("voice.key")!({ space_id: "sp_1", channel_id: "ch_1", sealed: 4 });
  realtime.handlers.get("voice.key")!({ space_id: "sp_1", channel_id: "ch_1", sealed: "abcde" });
  await joining;
  expect(keys.openCallKey).toHaveBeenCalledWith("abcde");
  const active = useCallStore.getState().active;
  expect(active?.key[0]).toBe(5);
  expect(active?.video).toBe(true);
  expect(active?.muted).toBe(true);
});

it("says the key couldn't be opened and leaves the channel", async () => {
  room.checkCallRoom.mockResolvedValue({ full: false, people: ["ben"] });
  keys.openCallKey.mockRejectedValueOnce(new Error("bad"));
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ben", "ana"]);
  await vi.waitFor(() => expect(sentOf("voice.key_request")).toHaveLength(1));
  realtime.handlers.get("voice.key")!({ space_id: "sp_1", channel_id: "ch_1", sealed: "zz" });
  await joining;
  expect(ui.notify).toHaveBeenCalledWith({
    message: "The call’s key couldn’t be opened.",
    tone: "error",
  });
  expect(useCallStore.getState().active).toBeNull();
  expect(realtime.sent.at(-1)).toEqual({ type: "voice", space_id: "sp_1", channel_id: "" });
});

it("starts a new key when nobody in a room the server can't list answers", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  room.checkCallRoom.mockResolvedValue({ full: false });
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ben", "ana"]);
  await vi.waitFor(() => expect(sentOf("voice.key_request")).toHaveLength(1));
  await vi.advanceTimersByTimeAsync(10_000);
  await joining;
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Nobody in the channel answered with its key. Try again.",
    tone: "error",
  });
  expect(useCallStore.getState().active).toBeNull();
});

it("starts a new key when the server says the others are gone and nobody answers", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  room.checkCallRoom.mockResolvedValue({ full: false, people: ["ben"] });
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ben", "ana"]);
  await vi.waitFor(() => expect(sentOf("voice.key_request")).toHaveLength(1));
  await vi.advanceTimersByTimeAsync(10_000);
  await joining;
  expect(useCallStore.getState().active?.key[0]).toBe(7);
});

it("gives up when the server never lists the person in the channel", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  const joining = joinVoiceChannel(general, "ana");
  await vi.waitFor(() => expect(sentOf("voice")).toHaveLength(1));
  await vi.advanceTimersByTimeAsync(5_000);
  await joining;
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Couldn’t join the voice channel. Check your connection and try again.",
    tone: "error",
  });
  expect(realtime.sent.at(-1)).toEqual({ type: "voice", space_id: "sp_1", channel_id: "" });
});

it("says the channel is full when the server turns the person away", async () => {
  const joining = joinVoiceChannel(general, "ana");
  await vi.waitFor(() => expect(sentOf("voice")).toHaveLength(1));
  realtime.handlers.get("voice.full")!({ space_id: "sp_1", channel_id: "ch_1" });
  await joining;
  expect(ui.notify).toHaveBeenCalledWith({ message: "This channel is full.", tone: "error" });
  expect(useCallStore.getState().active).toBeNull();
});

it("says the channel is full when the call room is", async () => {
  room.checkCallRoom.mockResolvedValue({ full: true });
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ana"]);
  await joining;
  expect(ui.notify).toHaveBeenCalledWith({ message: "This channel is full.", tone: "error" });
});

it("won't join while in a direct call, or without end-to-end encryption", async () => {
  useCallStore.setState({
    active: {
      place: { kind: "dm", dmId: "dm_1" },
      room: "dm:dm_1",
      video: false,
      key: new Uint8Array(32),
      state: "live",
      caller: true,
      answered: true,
    },
  });
  await joinVoiceChannel(general, "ana");
  expect(ui.notify).toHaveBeenCalledWith({ message: "Leave the call you’re in first." });
  useCallStore.setState({ active: null });

  support.on = false;
  await joinVoiceChannel(general, "ana");
  expect(ui.notify).toHaveBeenLastCalledWith({
    message: "Calls need end-to-end encryption, which this computer can’t do.",
    tone: "error",
  });
  expect(sentOf("voice")).toHaveLength(0);
});

it("does nothing when already in that channel, and moves over from another one", async () => {
  const first = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ana"]);
  await first;
  realtime.sent.length = 0;
  await joinVoiceChannel(general, "ana");
  expect(realtime.sent).toHaveLength(0);

  const moving = joinVoiceChannel(lounge, "ana");
  expect(realtime.sent[0]).toEqual({ type: "voice", space_id: "sp_1", channel_id: "" });
  await listedOnceAsked("ch_2", ["ana"]);
  await moving;
  expect(useCallStore.getState().active?.place).toMatchObject({ channelId: "ch_2" });
});

it("drops an older join when another one starts", async () => {
  const older = joinVoiceChannel(general, "ana");
  const newer = joinVoiceChannel(lounge, "ana");
  await listedOnceAsked("ch_2", ["ana"]);
  await newer;
  present("ch_1", ["ana"]);
  await older;
  expect(useCallStore.getState().active?.place).toMatchObject({ channelId: "ch_2" });
  expect(ui.notify).not.toHaveBeenCalled();
});

it("seals the channel's current key for someone asking to join", async () => {
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"), new Uint8Array(32).fill(3));
  realtime.sent.length = 0;
  const ask = realtime.handlers.get("voice.key_request")!;
  ask({ space_id: "sp_1", channel_id: "ch_2", public_key: "p", key_id: "k", from: "ben" });
  ask({ space_id: "sp_1", channel_id: "ch_1", public_key: "", key_id: "k", from: "ben" });
  ask({ space_id: "sp_1", channel_id: "ch_1", public_key: "p", key_id: "k" });
  expect(keys.sealCallKey).not.toHaveBeenCalled();

  ask({
    space_id: "sp_1",
    channel_id: "ch_1",
    public_key: "ben-public",
    key_id: "kb",
    from: "ben",
  });
  await vi.waitFor(() => expect(sentOf("voice.key")).toHaveLength(1));
  expect(sentOf("voice.key")[0]).toEqual({
    type: "voice.key",
    space_id: "sp_1",
    channel_id: "ch_1",
    to_user_id: "ben",
    to_key_id: "kb",
    sealed: "sealed:3:ben-public",
  });

  useCallSession.setState({ controls: { baseKey: new Uint8Array(32).fill(9) } as never });
  ask({ space_id: "sp_1", channel_id: "ch_1", public_key: "cy-public", key_id: "kc", from: "cy" });
  await vi.waitFor(() => expect(sentOf("voice.key")).toHaveLength(2));
  expect(sentOf("voice.key")[1].sealed).toBe("sealed:9:cy-public");
});

it("ignores key requests while not in a voice channel", () => {
  realtime.handlers.get("voice.key_request")!({
    space_id: "sp_1",
    channel_id: "ch_1",
    public_key: "p",
    key_id: "k",
    from: "ben",
  });
  expect(keys.sealCallKey).not.toHaveBeenCalled();
});

it("leaves a channel that filled up before the call went live, but not a live one", () => {
  const full = realtime.handlers.get("voice.full")!;
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"), new Uint8Array(32));
  full({ space_id: "sp_1", channel_id: "ch_2" });
  expect(useCallStore.getState().active).not.toBeNull();
  useCallStore.getState().setLive();
  full({ space_id: "sp_1", channel_id: "ch_1" });
  expect(useCallStore.getState().active).not.toBeNull();
  useCallStore.setState({ active: { ...useCallStore.getState().active!, state: "connecting" } });
  full({ space_id: "sp_1", channel_id: "ch_1" });
  expect(useCallStore.getState().active).toBeNull();
  expect(ui.notify).toHaveBeenCalledWith({ message: "This channel is full, so you left it." });
  full({ space_id: "sp_1", channel_id: "ch_1" });
  expect(ui.notify).toHaveBeenCalledTimes(1);
});

it("says where it is again when the realtime connection comes back", async () => {
  for (const open of realtime.opens) open();
  expect(realtime.sent).toHaveLength(0);
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"), new Uint8Array(32));
  for (const open of realtime.opens) open();
  await vi.waitFor(() =>
    expect(realtime.sent).toContainEqual({
      type: "voice",
      space_id: "sp_1",
      channel_id: "ch_1",
      key_id: "own-key",
    }),
  );
});

it("tells everyone when the person leaves a voice channel", () => {
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"), new Uint8Array(32));
  useCallStore.getState().leave();
  expect(realtime.sent).toEqual([{ type: "voice", space_id: "sp_1", channel_id: "" }]);
});

it("lets apps see, join, mute and leave the voice channel", async () => {
  const heard = vi.fn();
  const stop = callsForApps.subscribe(heard);
  expect(callsForApps.current()).toBeNull();
  callsForApps.leave();

  const joining = callsForApps.join(general);
  await listedOnceAsked("ch_1", ["ana"]);
  await joining;
  expect(useCallStore.getState().active?.muted).toBe(true);
  expect(heard).toHaveBeenCalled();

  const set = vi.fn();
  useCallStore.setState({ mic: { on: true, set } });
  expect(callsForApps.current()).toEqual({
    spaceId: "sp_1",
    channelId: "ch_1",
    micOn: true,
    live: false,
    deafened: false,
  });
  callsForApps.setMuted(true);
  expect(set).toHaveBeenCalledWith(false);
  callsForApps.leave();
  expect(useCallStore.getState().active).toBeNull();
  stop();

  useDirectAccount.setState({ userId: undefined });
  await expect(callsForApps.join(general)).rejects.toThrow("Sign in to join a voice channel.");
});

it("passes the join's failure on to an app", async () => {
  room.checkCallRoom.mockResolvedValue({ full: true });
  const joining = callsForApps.join(general, { muted: false });
  await listedOnceAsked("ch_1", ["ana"]);
  await expect(joining).rejects.toThrow("This channel is full.");
});

it("gives screens the voice channel the person is in and who is speaking", () => {
  const channel = renderHook(() => useActiveVoiceChannel());
  const speaking = renderHook(() => useCallSpeaking());
  expect(channel.result.current).toBeUndefined();
  act(() => {
    useCallStore
      .getState()
      .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"), new Uint8Array(32));
    useCallStore.getState().setSpeaking(["ana", "ben"]);
  });
  expect(channel.result.current).toEqual(general);
  expect(speaking.result.current).toEqual(["ana", "ben"]);
  channel.unmount();
  speaking.unmount();
});
