import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
const realtime = vi.hoisted(() => ({
  handler: undefined as undefined | ((message: Record<string, unknown>) => void),
}));
vi.mock("@/features/spaces", () => ({
  onRealtimeMessage: (_kind: string, handler: (message: Record<string, unknown>) => void) => {
    realtime.handler = handler;
    return () => undefined;
  },
}));
vi.mock("@/features/direct/direct_account", () => ({ useDirectUserId: () => "me" }));
const dms = vi.hoisted(() => ({
  list: [
    { id: "dm_1", kind: "direct", members: [{ user_id: "ana", username: "Ana" }] },
    { id: "grp", kind: "group", members: [{ user_id: "ben", username: "Ben" }] },
  ],
}));
vi.mock("@/features/direct/direct_data", () => ({
  dmPath: (id: string) => `/dms/${id}`,
  peekDm: (id: string) => dms.list.find((dm) => dm.id === id),
  useDms: () => ({ data: dms.list }),
  useFriends: () => ({ data: { friends: [{ user_id: "cy", username: "Cy" }] } }),
}));
const status = vi.hoisted(() => ({ dnd: false }));
vi.mock("@/features/direct/status_store", () => ({ isDoNotDisturb: () => status.dnd }));
const keys = vi.hoisted(() => ({
  deviceCallKey: vi.fn(() => Promise.resolve()),
  openRingKey: vi.fn(() => Promise.resolve(new Uint8Array(32))),
  sealForDm: vi.fn(),
  newCallKey: vi.fn(() => new Uint8Array(32)),
}));
vi.mock("./call_keys", () => keys);
const sounds = vi.hoisted(() => ({ loops: [] as string[], stop: vi.fn() }));
vi.mock("./call_sounds", () => ({
  loopCallSound: (sound: string) => {
    sounds.loops.push(sound);
    return sounds.stop;
  },
  playCallSound: vi.fn(),
}));
vi.mock("./CallView", () => ({ CallFullscreen: () => null, CallMiniPlayer: () => null }));
vi.mock("./AgentCallSession", () => ({ AgentCallSession: () => <p>agent call</p> }));
vi.mock("./CallSession", () => ({
  CallSession: ({ call, maxPeople }: { call: { room: string }; maxPeople: number }) => (
    <p>{`session ${call.room} for ${maxPeople}`}</p>
  ),
}));
vi.mock("./agent_call_store", async () => {
  const { create } = await import("zustand");
  return { useAgentCall: create(() => ({ call: null as unknown })) };
});
const devices = vi.hoisted(() => ({ unwatch: vi.fn() }));
vi.mock("./call_devices", () => ({ watchSpeakerForSpeech: () => devices.unwatch }));
vi.mock("./call_support", () => ({ callEncryptionSupported: () => true }));
const api = vi.hoisted(() => ({
  ringDm: vi.fn(() => Promise.resolve()),
  callConfig: vi.fn(() => Promise.resolve({ enabled: true, max_people: 6 })),
}));
vi.mock("@/features/direct/api", () => ({ directAPI: api }));
vi.mock("./call_room", () => ({ checkCallRoom: vi.fn() }));

import { useAgentCall } from "./agent_call_store";
import type { LocalAgentCall } from "./local_agent_call";
import { useCallStore } from "./call_store";
import { IncomingCallHost } from "./IncomingCallHost";
import { useMissedCalls } from "./missed_calls";

function Where() {
  return <p>{`at ${useLocation().pathname}`}</p>;
}

function host() {
  return render(
    <MemoryRouter initialEntries={["/"]}>
      <IncomingCallHost />
      <Routes>
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>,
  );
}

const send = (message: Record<string, unknown>) => act(() => realtime.handler?.(message));

const calling = (dmId = "dm_1", extra: object = {}) =>
  act(() =>
    useCallStore.setState({
      active: {
        place: { kind: "dm", dmId },
        room: `dm:${dmId}`,
        video: false,
        key: new Uint8Array(32),
        state: "connecting",
        caller: true,
        answered: false,
        ...extra,
      },
    }),
  );

beforeEach(() => {
  status.dnd = false;
  sounds.loops.length = 0;
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  useCallStore.setState({ active: null, incoming: null });
  useAgentCall.setState({ call: null });
  useMissedCalls.setState({ byDm: {} });
  vi.clearAllMocks();
});

it("loads the call settings, publishes this computer's call key and watches the speaker", async () => {
  const { unmount } = host();
  await waitFor(() =>
    expect(useCallStore.getState().config).toEqual({ enabled: true, max_people: 6 }),
  );
  expect(keys.deviceCallKey).toHaveBeenCalled();
  unmount();
  expect(devices.unwatch).toHaveBeenCalled();
});

it("rings for an incoming call, names the caller and declines it", () => {
  host();
  send({
    state: "ringing",
    dm_id: "dm_1",
    from: "ana",
    video: true,
    sealed_keys: { me: "k", bad: 3 },
  });
  expect(useCallStore.getState().incoming).toEqual({
    dmId: "dm_1",
    from: "ana",
    video: true,
    sealedKeys: { me: "k" },
  });
  expect(screen.getByText("Ana is calling")).toBeTruthy();
  expect(sounds.loops).toContain("ring");
  fireEvent.click(screen.getByRole("button", { name: "Decline" }));
  expect(api.ringDm).toHaveBeenCalledWith("dm_1", "declined", true);
  expect(screen.queryByText("Ana is calling")).toBeNull();
  expect(sounds.stop).toHaveBeenCalled();
});

it("accepts a call and opens its conversation", async () => {
  host();
  send({ state: "ringing", dm_id: "dm_1", from: "ana" });
  fireEvent.click(screen.getByRole("button", { name: "Accept" }));
  await screen.findByText("at /dms/dm_1");
  expect(await screen.findByText("session dm:dm_1 for 6")).toBeTruthy();
  expect(api.ringDm).toHaveBeenCalledWith("dm_1", "answered", false);
});

it("names a caller found only among friends, or someone unknown", () => {
  host();
  send({ state: "ringing", dm_id: "dm_9", from: "cy" });
  expect(screen.getByText("Cy is calling")).toBeTruthy();
  send({ state: "ringing", dm_id: "dm_8", from: "zed" });
  expect(screen.getByText("Someone is calling")).toBeTruthy();
});

it("ignores its own ring, rings with no sender, and messages without a conversation", () => {
  host();
  send({ state: "ringing", dm_id: "dm_1", from: "me" });
  send({ state: "ringing", dm_id: "dm_1" });
  send({ state: "ringing", from: "ana" });
  send({ state: "ringing", dm_id: 5, from: "ana" });
  expect(useCallStore.getState().incoming).toBeNull();
});

it("marks a call missed instead of ringing while do not disturb is on", () => {
  status.dnd = true;
  host();
  send({ state: "ringing", dm_id: "dm_1", from: "ana", video: true });
  expect(useCallStore.getState().incoming).toBeNull();
  expect(useMissedCalls.getState().byDm.dm_1).toMatchObject({ from: "ana", video: true });
});

it("stops ringing when the caller hangs up, and when it was answered on another computer", () => {
  host();
  send({ state: "ringing", dm_id: "dm_1", from: "ana" });
  send({ state: "ended", dm_id: "dm_1", from: "ana" });
  expect(useCallStore.getState().incoming).toBeNull();
  expect(useMissedCalls.getState().byDm.dm_1).toBeTruthy();
  send({ state: "ringing", dm_id: "dm_1", from: "ana" });
  send({ state: "answered", dm_id: "dm_1", from: "ana" });
  expect(useCallStore.getState().incoming).not.toBeNull();
  send({ state: "answered", dm_id: "dm_1", from: "me" });
  expect(useCallStore.getState().incoming).toBeNull();
});

it("ends a call you started when they are busy, or when they decline", () => {
  host();
  calling();
  expect(sounds.loops).toContain("ringback");
  send({ state: "busy", dm_id: "dm_1", from: "ana" });
  expect(ui.notify).toHaveBeenCalledWith({ message: "Ana is in another call." });
  expect(useCallStore.getState().active).toBeNull();
  calling();
  send({ state: "declined", dm_id: "dm_1", from: "zed" });
  expect(ui.notify).toHaveBeenCalledWith({ message: "They declined the call." });
  expect(useCallStore.getState().active).toBeNull();
});

it("keeps a group call going when one person is busy or declines", () => {
  host();
  calling("grp");
  send({ state: "busy", dm_id: "grp", from: "ben" });
  expect(useCallStore.getState().active).not.toBeNull();
  send({ state: "declined", dm_id: "grp", from: "ben" });
  expect(ui.notify).toHaveBeenCalledWith({ message: "Ben declined the call." });
  expect(useCallStore.getState().active).not.toBeNull();
});

it("ignores busy and declined for a call that was answered or is elsewhere", () => {
  host();
  calling("dm_1", { answered: true });
  send({ state: "busy", dm_id: "dm_1", from: "ana" });
  send({ state: "declined", dm_id: "dm_1", from: "ana" });
  send({ state: "busy", dm_id: "dm_2", from: "ana" });
  expect(useCallStore.getState().active).not.toBeNull();
  expect(ui.notify).not.toHaveBeenCalled();
});

it("gives up a call no one answers after thirty seconds", () => {
  vi.useFakeTimers();
  host();
  calling();
  act(() => vi.advanceTimersByTime(30_000));
  expect(useCallStore.getState().active).toBeNull();
  expect(ui.notify).toHaveBeenCalledWith({ message: "No one answered." });
});

it("stops ringing and marks the call missed when nobody picks up", () => {
  vi.useFakeTimers();
  host();
  send({ state: "ringing", dm_id: "dm_1", from: "ana" });
  act(() => vi.advanceTimersByTime(35_000));
  expect(useCallStore.getState().incoming).toBeNull();
  expect(useMissedCalls.getState().byDm.dm_1).toMatchObject({ from: "ana" });
});

it("shows an agent call while no people call is on", () => {
  useAgentCall.setState({ call: {} as unknown as LocalAgentCall });
  host();
  expect(screen.getByText("agent call")).toBeTruthy();
});
