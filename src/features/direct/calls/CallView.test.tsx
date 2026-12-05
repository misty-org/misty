import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
const agents = vi.hoisted(() => ({ screen: undefined as string | undefined }));
vi.mock("@/features/agents", () => ({
  AgentAvatar: ({ agent }: { agent: { name: string } }) => <span>{`avatar of ${agent.name}`}</span>,
  useAgentScreen: () => agents.screen,
  useCallAgentDrop: () => undefined,
}));
const settings = vi.hoisted(() => ({ openSettings: vi.fn() }));
vi.mock("@/features/settings", () => settings);
const spaces = vi.hoisted(() => ({ can: false }));
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  useMemberPicture: () => undefined,
  useSpaceCan: () => spaces.can,
}));
vi.mock("@/features/account", () => ({
  useAccountAvatarUrl: () => undefined,
  useUserStore: (select: (state: { me: { id: string; username: string } }) => unknown) =>
    select({ me: { id: "me", username: "Mia" } }),
}));
vi.mock("./call_devices", async (original) => ({
  ...(await original<object>()),
  useCallDevices: () => [],
}));

import { CallFullscreen, CallMiniPlayer, CallStageView } from "./CallView";
import { useCallSession, type CallWhere } from "./call_session_store";
import type { CallAgentPart } from "./UseCallAgent";
import type { CallControls, CallPerson, CallVideo } from "./use_live_kit_call";

const video = () =>
  ({ attach: vi.fn(), detach: vi.fn() }) as unknown as CallVideo & {
    attach: ReturnType<typeof vi.fn>;
    detach: ReturnType<typeof vi.fn>;
  };

const person = (id: string, extra: Partial<CallPerson> = {}): CallPerson => ({
  id,
  name: id,
  self: false,
  speaking: false,
  micOn: true,
  sharing: false,
  watching: false,
  weak: false,
  hand: false,
  deafened: false,
  volume: 1,
  audio: [],
  ...extra,
});

function controlsWith(people: CallPerson[], extra: Partial<CallControls> = {}): CallControls {
  return {
    room: null,
    people,
    baseKey: new Uint8Array(32),
    micOn: true,
    cameraOn: false,
    screenOn: false,
    reconnecting: false,
    deafened: false,
    handUp: false,
    noiseReduction: true,
    silentMic: false,
    captionsOn: false,
    captions: [],
    offerLowerHand: false,
    toggleDeafen: vi.fn(),
    toggleHand: vi.fn(),
    toggleCaptions: vi.fn(),
    lowerHandOf: vi.fn(),
    moderate: vi.fn(),
    react: vi.fn(),
    setNoiseReduction: vi.fn(),
    setVolume: vi.fn(),
    activeDevice: vi.fn(() => ""),
    pickDevice: vi.fn(),
    toggleMic: vi.fn(),
    toggleCamera: vi.fn(),
    toggleScreen: vi.fn(),
    watch: vi.fn(),
    leave: vi.fn(),
    ...extra,
  };
}

const where = (extra: Partial<CallWhere> = {}): CallWhere => ({
  kind: "people",
  title: "Ana",
  live: true,
  canShow: true,
  open: vi.fn(),
  isHome: () => false,
  ...extra,
});

const names: Record<string, string> = { me: "me-id", ana: "Ana", ben: "Ben" };

function publish(
  w: CallWhere | null,
  controls: CallControls | null,
  agent: CallAgentPart | null = null,
) {
  useCallSession.getState().publish({
    where: w,
    controls,
    agent,
    nameOf: (id) => names[id] ?? id,
    faceOf: () => undefined,
  });
}

beforeEach(() => {
  useCallSession.getState().clear();
  spaces.can = false;
  agents.screen = undefined;
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it("shows nothing until the call has controls", () => {
  publish(where(), null);
  const { container } = render(<CallStageView />);
  expect(container.textContent).toBe("");
});

it("shows everyone in the call with your own name and theirs", () => {
  const camera = video();
  publish(
    where(),
    controlsWith([
      person("me", { self: true }),
      person("ana", { camera, speaking: true }),
      person("ben", { micOn: false }),
    ]),
  );
  const { unmount } = render(<CallStageView />);
  expect(screen.getByLabelText("Mia")).toBeTruthy();
  expect(screen.getByLabelText("Ana, speaking")).toBeTruthy();
  expect(screen.getByLabelText("Ben")).toBeTruthy();
  expect(camera.attach).toHaveBeenCalled();
  unmount();
  expect(camera.detach).toHaveBeenCalled();
});

it("drives the call from its bar", () => {
  const controls = controlsWith([person("me", { self: true }), person("ana")]);
  publish(where(), controls);
  render(<CallStageView />);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  fireEvent.click(screen.getByRole("button", { name: "Deafen" }));
  fireEvent.click(screen.getByRole("button", { name: "Turn camera on" }));
  fireEvent.click(screen.getByRole("button", { name: "Share screen" }));
  fireEvent.click(screen.getByRole("button", { name: "Raise hand" }));
  fireEvent.click(screen.getByRole("button", { name: "Turn captions on" }));
  fireEvent.click(screen.getByRole("button", { name: "Leave" }));
  expect(controls.toggleMic).toHaveBeenCalled();
  expect(controls.toggleDeafen).toHaveBeenCalled();
  expect(controls.toggleCamera).toHaveBeenCalled();
  expect(controls.toggleScreen).toHaveBeenCalled();
  expect(controls.toggleHand).toHaveBeenCalled();
  expect(controls.toggleCaptions).toHaveBeenCalled();
  expect(controls.leave).toHaveBeenCalled();
});

it("holds the bar's controls until the call is live", () => {
  publish(where({ live: false }), controlsWith([person("me", { self: true })]));
  render(<CallStageView />);
  expect((screen.getByRole("button", { name: "Mute" }) as HTMLButtonElement).disabled).toBe(true);
  expect((screen.getByRole("button", { name: "Raise hand" }) as HTMLButtonElement).disabled).toBe(
    true,
  );
});

it("says what each control does now while it is on", () => {
  publish(
    where(),
    controlsWith([person("me", { self: true })], {
      micOn: false,
      deafened: true,
      cameraOn: true,
      screenOn: true,
      handUp: true,
      captionsOn: true,
      captions: [
        { key: "1", person: "me", text: "hello" },
        { key: "2", person: "ana", text: "hi" },
      ] as never,
    }),
  );
  render(<CallStageView />);
  for (const name of [
    "Unmute",
    "Undeafen",
    "Turn camera off",
    "Stop sharing",
    "Lower hand",
    "Turn captions off",
  ])
    expect(screen.getByRole("button", { name })).toBeTruthy();
  expect(screen.getByText("hello")).toBeTruthy();
  expect(screen.getByText("hi")).toBeTruthy();
});

it("leaves out sharing for a call that can't show, and the people tools for an agent call", () => {
  publish(where({ kind: "agent", canShow: false }), controlsWith([person("me", { self: true })]));
  render(<CallStageView />);
  expect(screen.queryByRole("button", { name: "Share screen" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Raise hand" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Turn captions on" })).toBeNull();
});

it("offers to watch someone's shared screen, then zooms it and stops watching", () => {
  const share = video();
  const sharing = person("ana", { sharing: true, screen: share });
  const controls = controlsWith([person("me", { self: true }), sharing]);
  publish(where(), controls);
  const { rerender } = render(<CallStageView />);
  expect(screen.getByText("Ana is sharing their screen")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Watch" }));
  expect(controls.watch).toHaveBeenCalledWith("ana", true);
  act(() =>
    publish(
      where(),
      controlsWith([person("me", { self: true }), { ...sharing, watching: true }], {
        watch: controls.watch,
      }),
    ),
  );
  rerender(<CallStageView />);
  expect(screen.getByLabelText("Ana’s screen")).toBeTruthy();
  expect(share.attach).toHaveBeenCalled();
  expect((screen.getByRole("button", { name: "Zoom out" }) as HTMLButtonElement).disabled).toBe(
    true,
  );
  fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
  expect(useCallSession.getState().screenZoom).toBe(1.5);
  fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
  fireEvent.click(screen.getByRole("button", { name: "Zoom out" }));
  expect(useCallSession.getState().screenZoom).toBe(1.5);
  fireEvent.click(screen.getByRole("button", { name: "Stop watching" }));
  expect(controls.watch).toHaveBeenCalledWith("ana", false);
});

it("focuses on someone picked from their tile's menu and goes back to everyone", () => {
  publish(where(), controlsWith([person("me", { self: true }), person("ana")]));
  render(<CallStageView />);
  const more = screen.getAllByRole("button", { name: "More", hidden: true });
  fireEvent.keyDown(more[1], { key: "Enter" });
  fireEvent.click(screen.getByRole("menuitem", { name: "Focus" }));
  expect(useCallSession.getState().pinned).toBe("ana");
});

it("lets a voice channel's moderator act on someone from their tile", () => {
  spaces.can = true;
  const controls = controlsWith([person("me", { self: true }), person("ana")]);
  publish(where({ voiceSpaceId: "sp_1" }), controls);
  render(<CallStageView />);
  fireEvent.keyDown(screen.getAllByRole("button", { name: "More", hidden: true })[1], {
    key: "Enter",
  });
  fireEvent.click(screen.getByRole("menuitem", { name: "Remove from call" }));
  expect(controls.moderate).toHaveBeenCalledWith("ana", "remove");
});

it("goes full screen, and to voice settings from a device menu", () => {
  publish(where(), controlsWith([person("me", { self: true })]));
  render(<CallStageView />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  expect(useCallSession.getState().fullscreen).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Exit full screen" }));
  expect(useCallSession.getState().fullscreen).toBe(false);
  act(() => useCallSession.getState().setDevicesOpen("sound"));
  fireEvent.click(screen.getByRole("menuitem", { name: "Voice settings" }));
  expect(settings.openSettings).toHaveBeenCalledWith("voice");
});

it("keeps the microphone's menu away when the system picks the microphone", () => {
  publish(where(), controlsWith([person("me", { self: true })], { systemMic: true }));
  render(<CallStageView />);
  expect(screen.queryByRole("button", { name: "Microphone settings" })).toBeNull();
  expect(screen.getByRole("button", { name: "Sound settings" })).toBeTruthy();
});

it("shows the agents in the call, their screen while they work, and sends one away", () => {
  agents.screen = "data:image/png;base64,AA";
  const remove = vi.fn();
  const agent = {
    agents: [
      {
        key: "a1",
        name: "Scout",
        state: "working",
        mine: true,
        owner: "me",
        conversationId: "c1",
        profile: { id: "ag_1", name: "Scout" },
      },
      {
        key: "a2",
        name: "Atlas",
        state: "speaking",
        mine: false,
        owner: "ana",
        conversationId: "c2",
      },
    ],
    remove,
    rows: <p>agent rows</p>,
    trigger: <p>agent trigger</p>,
  } as unknown as CallAgentPart;
  publish(where(), controlsWith([person("me", { self: true })]), agent);
  render(<CallStageView />);
  expect(screen.getByLabelText("Scout’s screen")).toBeTruthy();
  expect(screen.getByLabelText("Atlas, Ana’s agent, speaking")).toBeTruthy();
  expect(screen.getByText("agent rows")).toBeTruthy();
  expect(screen.getByText("agent trigger")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Send Scout away" }));
  expect(remove).toHaveBeenCalledWith("ag_1");
});

it("plays the featured video in picture in picture where the system allows", async () => {
  const camera = video();
  Object.defineProperty(document, "pictureInPictureEnabled", { configurable: true, value: true });
  const request = vi.fn(() => Promise.reject(new Error("no")));
  Object.defineProperty(HTMLVideoElement.prototype, "requestPictureInPicture", {
    configurable: true,
    value: request,
  });
  publish(where(), controlsWith([person("me", { self: true }), person("ana", { camera })]));
  render(<CallStageView />);
  fireEvent.click(screen.getByRole("button", { name: "Picture in picture" }));
  expect(request).toHaveBeenCalled();
  await vi.waitFor(() =>
    expect(ui.notify).toHaveBeenCalledWith({
      message: "Picture in picture didn't start.",
      tone: "error",
    }),
  );
  Object.defineProperty(document, "pictureInPictureEnabled", {
    configurable: true,
    value: undefined,
  });
});

it("shows the stage full screen only while asked, and leaves full screen on Escape", () => {
  publish(where({ title: "Team call" }), controlsWith([person("me", { self: true })]));
  const { rerender } = render(<CallFullscreen />);
  expect(screen.queryByText("Team call")).toBeNull();
  act(() => useCallSession.getState().setFullscreen(true));
  rerender(<CallFullscreen />);
  expect(screen.getByText("Team call")).toBeTruthy();
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useCallSession.getState().fullscreen).toBe(false);
});

it("floats a small player away from the call, which mutes, leaves and goes back", () => {
  const w = where({ title: "Ana" });
  const controls = controlsWith([person("me", { self: true }), person("ana", { speaking: true })]);
  publish(w, controls);
  render(
    <MemoryRouter>
      <CallMiniPlayer />
    </MemoryRouter>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  fireEvent.click(screen.getByRole("button", { name: "Leave" }));
  fireEvent.click(screen.getByRole("button", { name: "Go back to the call" }));
  expect(controls.toggleMic).toHaveBeenCalled();
  expect(controls.leave).toHaveBeenCalled();
  expect(w.open).toHaveBeenCalled();
});

it("hides the small player on the call's own page and while full screen", () => {
  publish(where({ isHome: () => true }), controlsWith([person("me", { self: true })]));
  const first = render(
    <MemoryRouter>
      <CallMiniPlayer />
    </MemoryRouter>,
  );
  expect(first.container.textContent).toBe("");
  cleanup();
  publish(where(), controlsWith([person("me", { self: true })]));
  act(() => useCallSession.getState().setFullscreen(true));
  const second = render(
    <MemoryRouter>
      <CallMiniPlayer />
    </MemoryRouter>,
  );
  expect(second.container.textContent).toBe("");
});

it("shows an agent's face in the small player when no one else is there, or your own", () => {
  const agent = {
    agents: [
      {
        key: "a1",
        name: "Scout",
        state: "listening",
        mine: true,
        owner: "me",
        profile: { id: "ag_1", name: "Scout" },
      },
    ],
  } as unknown as CallAgentPart;
  publish(where(), controlsWith([person("me", { self: true })], { micOn: false }), agent);
  render(
    <MemoryRouter>
      <CallMiniPlayer />
    </MemoryRouter>,
  );
  expect(screen.getByText("avatar of Scout")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Unmute" })).toBeTruthy();
  cleanup();
  publish(where(), controlsWith([person("me", { self: true })]));
  render(
    <MemoryRouter>
      <CallMiniPlayer />
    </MemoryRouter>,
  );
  expect(screen.getByRole("button", { name: "Go back to the call" })).toBeTruthy();
});
