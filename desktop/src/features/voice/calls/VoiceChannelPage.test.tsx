import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { VoiceChannelPage } from "./VoiceChannelPage";

const model = vi.hoisted(() => ({
  shown: true,
  camera: "chosen",
  join: vi.fn(),
  notify: vi.fn(),
  getUserMedia: vi.fn(),
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: model.notify,
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => model.shown,
  useWorkspaceViewTitle: vi.fn(),
}));
vi.mock("@/features/spaces", () => ({
  useSpaceConversations: () => ({ conversations: [{ id: "room", title: "Studio" }] }),
  useSpacesStore: () => [],
  useVoicePresence: () => [],
  useMemberPicture: () => undefined,
  watchVoicePresence: () => () => undefined,
}));
vi.mock("@/shared/lib/signedInAccount", () => ({ useSignedInUserId: () => "me" }));
vi.mock("@misty/work/calls/callAudio", () => ({
  useCallAudio: () => ({ micOn: true, toggleMic: vi.fn() }),
}));
vi.mock("./CallAudioControls", () => ({ MicrophoneMenu: () => null }));
vi.mock("./callDevices", () => ({ useSavedCamera: () => model.camera }));
vi.mock("./DeviceChoices", () => ({ DeviceChoices: () => null }));
vi.mock("./OwnCallFace", () => ({ OwnCallFace: () => null, useOwnCallName: () => "You" }));
vi.mock("@misty/work/calls/voiceChannels", () => ({ joinVoiceChannel: model.join }));

const originalMedia = Object.getOwnPropertyDescriptor(navigator, "mediaDevices");
const lobby = (channelId = "room") => <VoiceChannelPage spaceId="space" channelId={channelId} />;
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
function media() {
  const track = Object.assign(new EventTarget(), { readyState: "live", stop: vi.fn() });
  const stream = { getTracks: () => [track], getVideoTracks: () => [track] };
  return { track, stream };
}
beforeEach(() => {
  model.shown = true;
  model.camera = "chosen";
  model.join.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: { getUserMedia: model.getUserMedia },
  });
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
  if (originalMedia) Object.defineProperty(navigator, "mediaDevices", originalMedia);
  else Reflect.deleteProperty(navigator, "mediaDevices");
});

it("starts only a requested preview and releases the camera while another tab is shown", async () => {
  const { track, stream } = media();
  model.getUserMedia.mockResolvedValue(stream);
  const { rerender } = render(lobby());
  expect(model.getUserMedia).not.toHaveBeenCalled();
  click("Turn camera on");
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Join" }).hasAttribute("disabled")).toBe(false),
  );
  expect(model.getUserMedia).toHaveBeenCalledWith({
    audio: false,
    video: { deviceId: { exact: "chosen" } },
  });
  model.shown = false;
  rerender(lobby());
  expect(track.stop).toHaveBeenCalledTimes(1);
  model.shown = true;
  rerender(lobby());
  expect(screen.getByRole("button", { name: "Turn camera on" })).toBeTruthy();
  expect(model.getUserMedia).toHaveBeenCalledTimes(1);
  expect(model.join).not.toHaveBeenCalled();
});

it("drops a pending preview when the channel changes and never joins on a late response", async () => {
  const { track, stream } = media();
  let resolve!: (value: unknown) => void;
  model.getUserMedia.mockReturnValue(
    new Promise((done) => {
      resolve = done;
    }),
  );
  const { rerender } = render(lobby());
  click("Turn camera on");
  expect(screen.getByRole("button", { name: "Join" }).hasAttribute("disabled")).toBe(true);
  rerender(lobby("other"));
  await act(async () => resolve(stream));
  expect(track.stop).toHaveBeenCalledTimes(1);
  expect(model.join).not.toHaveBeenCalled();
  expect(model.notify).not.toHaveBeenCalled();
});

it("restores audio-only mode after denied camera permission", async () => {
  model.getUserMedia.mockRejectedValue(new Error("denied"));
  render(lobby());
  click("Turn camera on");
  await screen.findByRole("button", { name: "Turn camera on" });
  expect(model.notify).toHaveBeenCalledWith(expect.objectContaining({ tone: "error" }));
  await act(async () => {
    click("Join");
  });
  expect(model.join).toHaveBeenCalledWith(expect.objectContaining({ channelId: "room" }), "me", {
    video: false,
    muted: false,
  });
});

it("stops and discards the preview if the device disconnects", async () => {
  const { track, stream } = media();
  model.getUserMedia.mockResolvedValue(stream);
  render(lobby());
  await act(async () => {
    click("Turn camera on");
  });
  act(() => {
    track.dispatchEvent(new Event("ended"));
  });
  expect(track.stop).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "Turn camera on" })).toBeTruthy();
  expect(model.join).not.toHaveBeenCalled();
});
