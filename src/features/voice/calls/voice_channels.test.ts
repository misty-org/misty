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

const room = vi.hoisted(() => ({
  checkCallRoom: vi.fn(() =>
    Promise.resolve<{ full: boolean }>({ full: false }),
  ),
}));
vi.mock("./call_room", () => room);

vi.mock("./call_api", () => ({ callAPI: {} }));

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { useVoicePresence } from "@/features/spaces";
import { useSignedInAccount } from "@/shared/lib/signed_in_account";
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
  room.checkCallRoom.mockReset().mockResolvedValue({ full: false });
  ui.notify.mockClear();
  useSignedInAccount.setState({ userId: "ana" });
});

afterEach(() => {
  vi.useRealTimers();
  useCallStore.setState({ active: null, mic: null, audio: null, speaking: [] });
  useVoicePresence.setState({ bySpace: {} });
  realtime.sent.length = 0;
});

it("joins a channel once the server lists the person in it", async () => {
  const joining = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ana"]);
  await joining;
  expect(sentOf("voice")[0]).toEqual({ type: "voice", space_id: "sp_1", channel_id: "ch_1" });
  expect(room.checkCallRoom).toHaveBeenCalledWith(voiceRoom("sp_1", "ch_1"));
  const active = useCallStore.getState().active;
  expect(active?.place).toEqual({ kind: "voice", ...general });
  expect(active?.muted).toBe(false);
  expect(ui.notify).not.toHaveBeenCalled();
});

it("joins with the camera on and muted when asked to", async () => {
  const joining = joinVoiceChannel(general, "ana", { video: true, muted: true });
  await listedOnceAsked("ch_1", ["ben", "ana"]);
  await joining;
  const active = useCallStore.getState().active;
  expect(active?.video).toBe(true);
  expect(active?.muted).toBe(true);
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
  await joinVoiceChannel(general, "ana");
  expect(ui.notify).toHaveBeenCalledWith({ message: "This channel is full.", tone: "error" });
});

it("does nothing when already in that channel, and moves over from another one", async () => {
  const first = joinVoiceChannel(general, "ana");
  await listedOnceAsked("ch_1", ["ana"]);
  await first;
  realtime.sent.length = 0;
  await joinVoiceChannel(general, "ana");
  expect(realtime.sent).toHaveLength(0);

  const moving = joinVoiceChannel(lounge, "ana");
  await listedOnceAsked("ch_2", ["ana"]);
  await moving;
  expect(realtime.sent[0]).toEqual({ type: "voice", space_id: "sp_1", channel_id: "" });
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

it("leaves a channel that filled up before the call went live, but not a live one", () => {
  const full = realtime.handlers.get("voice.full")!;
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"));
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

it("says where it is again when the realtime connection comes back", () => {
  for (const open of realtime.opens) open();
  expect(realtime.sent).toHaveLength(0);
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"));
  for (const open of realtime.opens) open();
  expect(realtime.sent).toContainEqual({ type: "voice", space_id: "sp_1", channel_id: "ch_1" });
});

it("tells everyone when the person leaves a voice channel", () => {
  useCallStore
    .getState()
    .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"));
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

  useSignedInAccount.setState({ userId: undefined });
  await expect(callsForApps.join(general)).rejects.toThrow("Sign in to join a voice channel.");
});

it("passes the join's failure on to an app", async () => {
  room.checkCallRoom.mockResolvedValue({ full: true });
  await expect(callsForApps.join(general, { muted: false })).rejects.toThrow(
    "This channel is full.",
  );
});

it("gives screens the voice channel the person is in and who is speaking", () => {
  const channel = renderHook(() => useActiveVoiceChannel());
  const speaking = renderHook(() => useCallSpeaking());
  expect(channel.result.current).toBeUndefined();
  act(() => {
    useCallStore
      .getState()
      .join({ kind: "voice", ...general }, voiceRoom("sp_1", "ch_1"));
    useCallStore.getState().setSpeaking(["ana", "ben"]);
  });
  expect(channel.result.current).toEqual(general);
  expect(speaking.result.current).toEqual(["ana", "ben"]);
  channel.unmount();
  speaking.unmount();
});
