import { beforeEach, expect, it } from "vitest";
import { callPath, useCallSession, voicePath } from "./call_session_store";
import type { ActiveCall } from "./call_store";

beforeEach(() => useCallSession.getState().clear());

it("builds the address of a voice channel and of a direct message's call", () => {
  expect(voicePath("sp 1", "ch/2")).toBe("/spaces/sp%201/voice/ch%2F2");
  const base = {
    room: "r",
    video: false,
    key: new Uint8Array(32),
    state: "live",
    caller: false,
    answered: true,
  } as const;
  expect(callPath({ ...base, place: { kind: "dm", dmId: "dm_1" } } as ActiveCall)).toBe(
    "/dms/dm_1",
  );
  expect(
    callPath({
      ...base,
      place: { kind: "voice", spaceId: "s", channelId: "c", name: "General" },
    } as ActiveCall),
  ).toBe("/spaces/s/voice/c");
});

it("clears a call's view state when the call goes", () => {
  const state = useCallSession.getState();
  state.setFullscreen(true);
  state.pin("ana");
  state.setDevicesOpen("camera");
  state.setScreenZoom(2);
  state.setPipCorner("top-left");
  expect(useCallSession.getState()).toMatchObject({
    fullscreen: true,
    pinned: "ana",
    devicesOpen: "camera",
    screenZoom: 2,
    pipCorner: "top-left",
  });
  useCallSession.getState().clear();
  expect(useCallSession.getState()).toMatchObject({
    fullscreen: false,
    pinned: null,
    devicesOpen: null,
    screenZoom: 1,
    pipCorner: "top-left",
    where: null,
  });
});

it("publishes who is in the call and how to name them", () => {
  const nameOf = (id: string) => `name of ${id}`;
  useCallSession.getState().publish({
    where: null,
    controls: null,
    agent: null,
    nameOf,
    faceOf: () => ({ avatar_version: 2 }),
  });
  expect(useCallSession.getState().nameOf("ana")).toBe("name of ana");
  expect(useCallSession.getState().faceOf("ana")).toEqual({ avatar_version: 2 });
});
