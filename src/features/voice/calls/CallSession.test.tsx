import { act, cleanup, render, waitFor } from "@testing-library/react";
import {
  createMemoryRouter,
  MemoryRouter,
  Route,
  RouterProvider,
  Routes,
  useLocation,
} from "react-router-dom";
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
const hub = vi.hoisted(() => ({ get: vi.fn(), send: vi.fn() }));
vi.mock("@/api/realtime/realtime_extras", async (original) => ({
  ...(await original<object>()),
  onRealtimeMessage: () => () => {},
  sendRealtimeMessage: hub.send,
}));
vi.mock("@/features/spaces", () => ({
  hubAPI: { get: hub.get },
  spaceCoreEvent: "test:space-core",
  useSpacesStore: (select: (state: unknown) => unknown) =>
    select({ membersBySpace: { sp_1: [{ user_id: "ben", name: "Ben" }] } }),
}));
const live = vi.hoisted(() => ({ controls: {} as Record<string, unknown> }));
vi.mock("./use_live_kit_call", () => ({ useLiveKitCall: () => live.controls }));
vi.mock("./CallView", () => ({ CallFullscreen: () => null, CallMiniPlayer: () => null }));
const shortcuts = vi.hoisted(() => ({ live: [] as boolean[] }));
vi.mock("./use_call_shortcuts", () => ({
  useCallShortcuts: (_c: unknown, on: boolean) => shortcuts.live.push(on),
}));

import { CallSession } from "./CallSession";
import { CallHost } from "./CallHost";
import { useCallSession } from "./call_session_store";
import { useCallStore, type ActiveCall } from "./call_store";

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

const liveCall = {
  place: { kind: "voice", spaceId: "sp_1", channelId: "ch_2", name: "Studio" },
  room: "space:sp_1:voice:ch_2",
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
  hub.get.mockReset().mockResolvedValue(null);
  hub.send.mockReset();
});

afterEach(() => {
  cleanup();
  notices.seen.length = 0;
  shortcuts.live.length = 0;
});

it("plays each other person's audio and lets it go when they leave", () => {
  const first = track("t1");
  live.controls = controls({
    people: [person("me", { self: true }), person("ana", { audio: [first] })],
  });
  const { container, rerender } = show(liveCall);
  const audio = container.querySelector("audio")!;
  expect(first.attach).toHaveBeenCalledWith(audio);
  expect(audio.muted).toBe(false);
  live.controls = controls({ people: [person("me", { self: true })] });
  rerender(
    <MemoryRouter>
      <CallSession call={liveCall} maxPeople={8} />
    </MemoryRouter>,
  );
  expect(first.detach).toHaveBeenCalledWith(audio);
});

it("silences everyone while deafened", () => {
  live.controls = controls({ deafened: true });
  const { container } = show(liveCall);
  expect(container.querySelector("audio")!.muted).toBe(true);
});

it("keeps the same active call and audio track while switching Team, Terminal and Workbench", async () => {
  const first = track("voice");
  live.controls = controls({ people: [person("ana", { audio: [first] })] });
  const original = useCallStore.getState();
  useCallStore.setState({ active: liveCall, loadConfig: vi.fn() });
  const router = createMemoryRouter(
    [
      {
        path: "*",
        element: (
          <>
            <CallHost />
            <Where />
          </>
        ),
      },
    ],
    { initialEntries: ["/spaces/sp_1/voice/ch_2"] },
  );
  const { container, unmount } = render(<RouterProvider router={router} />);
  try {
    await waitFor(() => expect(first.attach).toHaveBeenCalledTimes(1));
    const audio = container.querySelector("audio");
    for (const route of ["social/misty?team=1", "terminal", "workbench"]) {
      await act(async () => {
        await router.navigate("/spaces/sp_1/" + route);
      });
      expect(useCallStore.getState().active).toBe(liveCall);
      expect(useCallSession.getState().where?.live).toBe(true);
      expect(container.querySelector("audio")).toBe(audio);
      expect(first.detach).not.toHaveBeenCalled();
    }
    act(() => useCallStore.getState().leave());
    expect(first.detach).toHaveBeenCalledExactlyOnceWith(audio);
  } finally {
    unmount();
    router.dispose();
    useCallStore.setState(original);
  }
});

it("publishes a live call that opens its voice channel", () => {
  show(liveCall);
  const session = useCallSession.getState();
  expect(session.where).toMatchObject({ kind: "people", title: "Studio", live: true });
  expect(session.faceOf("me")).toMatchObject({ username: "Mia" });
  const home = "/spaces/sp_1/voice/ch_2";
  expect(session.where?.isHome({ pathname: home, search: "" })).toBe(true);
  expect(session.where?.isHome({ pathname: "/spaces/sp_1/voice/ch_3", search: "" })).toBe(false);
  expect(shortcuts.live.at(-1)).toBe(true);
  act(() => session.where?.open());
  expect(document.querySelector("[data-testid=where]")?.textContent).toBe(home);
});

it("publishes a voice channel's call by its name, with its members' names", () => {
  live.controls = controls({ people: [person("me", { self: true }), person("ben")] });
  show(voiceCall);
  const session = useCallSession.getState();
  expect(session.where).toMatchObject({ title: "Lounge", live: false, voiceSpaceId: "sp_1" });
  expect(session.nameOf("ben")).toBe("Ben");
  expect(session.faceOf("ben")).toMatchObject({ name: "Ben" });
});

it("clears the session when the call closes", () => {
  live.controls = controls({ people: [person("me", { self: true })] });
  const { unmount } = show(liveCall);
  unmount();
  expect(useCallSession.getState().where).toBeNull();
});

it("ignores a previous space's late Hub and waits for an explicit join", async () => {
  let resolveOld!: (value: object) => void;
  const details = { enabled: true, conversation_id: "chat", voice_key_saved: true };
  hub.get
    .mockReturnValueOnce(
      new Promise((resolve) => {
        resolveOld = resolve;
      }),
    )
    .mockResolvedValueOnce({ ...details, space_id: "sp_2", name: "Second" });
  const { rerender } = show(liveCall);
  const next = { ...liveCall, place: { ...liveCall.place, spaceId: "sp_2", channelId: "ch_3" } };
  await act(async () => {
    rerender(
      <MemoryRouter>
        <CallSession call={next} maxPeople={8} />
      </MemoryRouter>,
    );
  });
  expect(useCallSession.getState().orchestrator?.name).toBe("Second");
  await act(async () => resolveOld({ ...details, space_id: "sp_1", name: "First" }));
  const active = useCallSession.getState().orchestrator;
  expect(active?.name).toBe("Second");
  expect(hub.send).not.toHaveBeenCalledWith(expect.objectContaining({ type: "core.voice.join" }));
  active?.join();
  expect(hub.send).toHaveBeenLastCalledWith({
    type: "core.voice.join",
    space_id: "sp_2",
    channel_id: "ch_3",
  });
});

it("says when it is reconnecting, when your hand is up while talking, and when the microphone is silent", () => {
  live.controls = controls({ reconnecting: false, offerLowerHand: true, silentMic: true });
  show(liveCall);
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
