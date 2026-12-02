import { act, cleanup, render } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const notices = vi.hoisted(() => ({
  seen: [] as { show: boolean; message: string; action?: { onSelect(): void } }[],
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  useNotice: (show: boolean, notice: { message: string; action?: { onSelect(): void } }) =>
    notices.seen.push({ show, ...notice }),
}));
vi.mock("@/features/account", () => ({
  useUserStore: (select: (state: { me: { id: string; username: string } }) => unknown) =>
    select({ me: { id: "me", username: "Mia" } }),
}));
vi.mock("@/features/spaces", () => ({
  useSpacesStore: (select: (state: unknown) => unknown) =>
    select({ membersBySpace: { sp_1: [{ user_id: "ben", name: "Ben" }] } }),
}));
vi.mock("@/features/direct/direct_data", () => ({
  useDms: () => ({ data: [{ id: "dm_1", members: [{ user_id: "ana", username: "Ana" }] }] }),
  dmPath: (id: string) => `/dms/${id}`,
}));
vi.mock("./call_store", () => ({
  dmOf: (call: { place: { kind: string; dmId?: string } }) =>
    call.place.kind === "dm" ? call.place.dmId : undefined,
}));
const live = vi.hoisted(() => ({ controls: {} as Record<string, unknown> }));
vi.mock("./use_live_kit_call", () => ({ useLiveKitCall: () => live.controls }));
const agent = vi.hoisted(() => ({ args: [] as { others: number; nameOf(id: string): string }[] }));
vi.mock("./UseCallAgent", () => ({
  useCallAgent: (args: { others: number; nameOf(id: string): string }) => {
    agent.args.push(args);
    return { rows: null, trigger: null, agents: [] };
  },
}));
const shortcuts = vi.hoisted(() => ({ live: [] as boolean[] }));
vi.mock("./use_call_shortcuts", () => ({
  useCallShortcuts: (_c: unknown, on: boolean) => shortcuts.live.push(on),
}));

import { CallSession } from "./CallSession";
import { useCallSession } from "./call_session_store";
import type { ActiveCall } from "./call_store";

const track = (id: string) => ({
  sid: id,
  attach: vi.fn(),
  detach: vi.fn(),
  mediaStreamTrack: { id },
});

const person = (id: string, extra: object = {}) => ({
  id,
  name: "",
  self: false,
  audio: [],
  ...extra,
});

function controls(extra: object = {}) {
  return {
    room: null,
    baseKey: new Uint8Array(1),
    people: [person("me", { self: true }), person("ana", { audio: [track("t1")] })],
    deafened: false,
    reconnecting: false,
    offerLowerHand: false,
    silentMic: false,
    micOn: true,
    toggleHand: vi.fn(),
    ...extra,
  };
}

const dmCall = {
  place: { kind: "dm", dmId: "dm_1" },
  room: "dm:dm_1",
  state: "live",
} as unknown as ActiveCall;
const voiceCall = {
  place: { kind: "voice", spaceId: "sp_1", channelId: "ch_1", name: "Lounge" },
  room: "space:sp_1:voice:ch_1",
  state: "connecting",
} as unknown as ActiveCall;

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>;
}

function show(call: ActiveCall) {
  return render(
    <MemoryRouter>
      <CallSession call={call} maxPeople={8} />
      <Routes>
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  live.controls = controls();
});

afterEach(() => {
  cleanup();
  notices.seen.length = 0;
  agent.args.length = 0;
  shortcuts.live.length = 0;
});

it("plays each other person's audio and lets it go when they leave", () => {
  const first = track("t1");
  live.controls = controls({
    people: [person("me", { self: true }), person("ana", { audio: [first] })],
  });
  const { container, rerender } = show(dmCall);
  const audio = container.querySelector("audio")!;
  expect(first.attach).toHaveBeenCalledWith(audio);
  expect(audio.muted).toBe(false);
  live.controls = controls({ people: [person("me", { self: true })] });
  rerender(
    <MemoryRouter>
      <CallSession call={dmCall} maxPeople={8} />
    </MemoryRouter>,
  );
  expect(first.detach).toHaveBeenCalledWith(audio);
});

it("silences everyone while deafened", () => {
  live.controls = controls({ deafened: true });
  const { container } = show(dmCall);
  expect(container.querySelector("audio")!.muted).toBe(true);
});

it("publishes a direct call named for the people in it, opening its conversation", () => {
  show(dmCall);
  const session = useCallSession.getState();
  expect(session.where).toMatchObject({ kind: "people", title: "Ana", live: true });
  expect(session.controls?.people.map((p) => p.name)).toEqual(["Someone", "Ana"]);
  expect(session.faceOf("ana")).toMatchObject({ username: "Ana" });
  expect(session.faceOf("me")).toMatchObject({ username: "Mia" });
  expect(session.where?.isHome({ pathname: "/dms/dm_1", search: "" })).toBe(true);
  expect(session.where?.isHome({ pathname: "/dms/dm_1/thread", search: "" })).toBe(true);
  expect(session.where?.isHome({ pathname: "/dms/dm_2", search: "" })).toBe(false);
  expect(agent.args.at(-1)?.others).toBe(1);
  expect(shortcuts.live.at(-1)).toBe(true);
  act(() => session.where?.open());
  expect(document.querySelector("[data-testid=where]")?.textContent).toBe("/dms/dm_1");
});

it("publishes a voice channel's call by its name, with its members' names", () => {
  live.controls = controls({ people: [person("me", { self: true }), person("ben")] });
  show(voiceCall);
  const session = useCallSession.getState();
  expect(session.where).toMatchObject({ title: "Lounge", live: false, voiceSpaceId: "sp_1" });
  expect(session.nameOf("ben")).toBe("Ben");
  expect(session.faceOf("ben")).toMatchObject({ name: "Ben" });
});

it("calls a call alone just a call, and clears the session when it closes", () => {
  live.controls = controls({ people: [person("me", { self: true })] });
  const { unmount } = show(dmCall);
  expect(useCallSession.getState().where?.title).toBe("Call");
  unmount();
  expect(useCallSession.getState().where).toBeNull();
});

it("says when it is reconnecting, when your hand is up while talking, and when the microphone is silent", () => {
  live.controls = controls({ reconnecting: false, offerLowerHand: true, silentMic: true });
  show(dmCall);
  const last = (message: RegExp) => notices.seen.filter((n) => message.test(n.message)).at(-1)!;
  expect(last(/Reconnecting/).show).toBe(false);
  const hand = last(/hand up/);
  expect(hand.show).toBe(true);
  hand.action?.onSelect();
  expect(live.controls.toggleHand as ReturnType<typeof vi.fn>).toHaveBeenCalled();
  const silent = last(/isn’t picking anything up/);
  expect(silent.show).toBe(true);
  silent.action?.onSelect();
  expect(useCallSession.getState().devicesOpen).toBe("audio");
});
