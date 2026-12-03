import { act, cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("@/features/account", () => ({
  useUserStore: (select: (state: { me: { id: string; username: string } }) => unknown) =>
    select({ me: { id: "me", username: "Mia" } }),
}));
const agents = vi.hoisted(() => ({ openAgentThread: vi.fn() }));
vi.mock("@/features/agents", () => agents);
const shortcuts = vi.hoisted(() => ({ live: [] as boolean[] }));
vi.mock("./use_call_shortcuts", () => ({
  useCallShortcuts: (_controls: unknown, live: boolean) => shortcuts.live.push(live),
}));
vi.mock("./call_store", async () => {
  const { create } = await import("zustand");
  return { useCallStore: create(() => ({ audio: null })) };
});

import { AgentCallSession } from "./AgentCallSession";
import { useSavedCamera } from "./call_devices";
import { useCallSession } from "./call_session_store";
import type { LocalAgentCall } from "./local_agent_call";

type View = ReturnType<LocalAgentCall["current"]>;

function fakeCall(view: Partial<View> = {}) {
  let current = {
    state: "connecting",
    micOn: true,
    hearing: false,
    deafened: false,
    camera: null,
    screen: null,
    ...view,
  } as View;
  const listeners = new Set<() => void>();
  return {
    agent: { id: "ag_1", name: "Scout" },
    conversationId: "conv_1",
    sees: true,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    current: () => current,
    set(next: Partial<View>) {
      current = { ...current, ...next };
      for (const listener of listeners) listener();
    },
    toggleMic: vi.fn(),
    toggleDeafen: vi.fn(),
    toggleCamera: vi.fn(() => Promise.resolve()),
    toggleScreen: vi.fn(() => Promise.resolve()),
    stopTurn: vi.fn(),
    end: vi.fn(),
  };
}

afterEach(() => {
  cleanup();
  useCallSession.getState().clear();
  shortcuts.live.length = 0;
});

it("publishes a call with an agent and clears it when it ends", () => {
  const call = fakeCall();
  const { unmount } = render(<AgentCallSession call={call as unknown as LocalAgentCall} />);
  const session = useCallSession.getState();
  expect(session.where).toMatchObject({
    kind: "agent",
    title: "Scout",
    live: false,
    canShow: true,
  });
  expect(session.agent?.agents[0]).toMatchObject({
    key: "ag_1",
    state: "listening",
    mine: true,
    conversationId: "conv_1",
  });
  expect(session.controls?.people[0]).toMatchObject({ id: "me", name: "Mia", self: true });
  expect(session.nameOf("me")).toBe("Mia");
  expect(session.nameOf("ag_1")).toBe("Scout");
  expect(session.faceOf("me")).toMatchObject({ id: "me" });
  expect(session.faceOf("x")).toBeUndefined();
  expect(shortcuts.live.at(-1)).toBe(false);
  session.where?.open();
  expect(agents.openAgentThread).toHaveBeenCalledWith("ag_1", "conv_1");
  expect(session.where?.isHome({ pathname: "/agents", search: "?conversation=conv_1" })).toBe(true);
  expect(session.where?.isHome({ pathname: "/agents", search: "?conversation=other" })).toBe(false);
  unmount();
  expect(useCallSession.getState().where).toBeNull();
});

it("hands the call's controls to the agent call", () => {
  const call = fakeCall({ state: "listening" });
  render(<AgentCallSession call={call as unknown as LocalAgentCall} />);
  const controls = useCallSession.getState().controls!;
  controls.toggleMic();
  controls.toggleDeafen();
  controls.toggleCamera();
  controls.toggleScreen();
  controls.leave();
  expect(call.toggleMic).toHaveBeenCalled();
  expect(call.toggleDeafen).toHaveBeenCalled();
  expect(call.toggleCamera).toHaveBeenCalled();
  expect(call.toggleScreen).toHaveBeenCalled();
  expect(call.end).toHaveBeenCalled();
  act(() => controls.pickDevice("videoinput", "cam-2"));
  expect(useSavedCamera.getState().value).toBe("cam-2");
  expect(useCallSession.getState().controls!.activeDevice("videoinput")).toBe("cam-2");
  expect(shortcuts.live.at(-1)).toBe(true);
});

it("follows the agent's state and shows your camera", () => {
  const call = fakeCall({ state: "listening" });
  render(<AgentCallSession call={call as unknown as LocalAgentCall} />);
  const stream = {} as MediaStream;
  act(() => call.set({ state: "speaking", camera: stream, hearing: true }));
  const session = useCallSession.getState();
  expect(session.agent?.agents[0].state).toBe("speaking");
  expect(session.controls?.cameraOn).toBe(true);
  expect(session.controls?.people[0].speaking).toBe(true);
  const video = document.createElement("video");
  const play = vi.spyOn(video, "play").mockResolvedValue(undefined);
  Object.defineProperty(video, "srcObject", { writable: true, value: null });
  session.controls?.people[0].camera?.attach(video);
  expect(video.srcObject).toBe(stream);
  expect(video.muted).toBe(true);
  expect(play).toHaveBeenCalled();
  session.controls?.people[0].camera?.detach(video);
  expect(video.srcObject).toBeNull();
});
