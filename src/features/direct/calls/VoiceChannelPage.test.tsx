import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
const titles = vi.hoisted(() => ({ set: vi.fn() }));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewTitle: titles.set }));
vi.mock("@/features/account", () => ({
  useAccountAvatarUrl: () => undefined,
  useUserStore: (select: (state: { me: { id: string; username: string } }) => unknown) =>
    select({ me: { id: "me", username: "Mia" } }),
}));
const spaces = vi.hoisted(() => ({ count: 0, unwatch: vi.fn(), watch: vi.fn() }));
vi.mock("@/features/spaces", () => ({
  useSpaceConversations: () => ({ conversations: [{ id: "ch_1", title: "Lounge" }] }),
  useVoicePresence: (select: (state: unknown) => unknown) =>
    select({
      bySpace: { sp_1: { ch_1: Array.from({ length: spaces.count }, (_, i) => `p${i}`) } },
    }),
  watchVoicePresence: (id: string) => {
    spaces.watch(id);
    return spaces.unwatch;
  },
}));
const account = vi.hoisted(() => ({ id: "me" as string | undefined }));
vi.mock("@/features/direct/direct_account", () => ({ useDirectUserId: () => account.id }));
vi.mock("./call_store", async () => {
  const { create } = await import("zustand");
  return { useCallStore: create(() => ({ active: null as unknown })) };
});
vi.mock("./CallView", () => ({ CallStageView: () => <p>call stage</p> }));
const voice = vi.hoisted(() => ({ join: vi.fn(() => Promise.resolve()) }));
vi.mock("./voice_channels", () => ({ joinVoiceChannel: voice.join }));
const lk = vi.hoisted(() => ({
  track: { attach: vi.fn(), detach: vi.fn(), stop: vi.fn() },
  create: vi.fn(),
}));
vi.mock("livekit-client", () => ({ createLocalVideoTrack: lk.create }));

import { useCallStore } from "./call_store";
import { useSavedCamera } from "./call_devices";
import { VoiceChannelPage } from "./VoiceChannelPage";

beforeEach(() => {
  spaces.count = 0;
  account.id = "me";
  lk.create.mockResolvedValue(lk.track);
  useSavedCamera.setState({ value: "" });
});

afterEach(() => {
  cleanup();
  useCallStore.setState({ active: null });
  vi.clearAllMocks();
});

it("shows the channel's lobby with who is there, and names its tab", () => {
  const { unmount } = render(
    <VoiceChannelPage spaceId="sp_1" channelId="ch_1" workspaceTabId="tab_1" />,
  );
  expect(screen.getAllByText("Lounge").length).toBeGreaterThan(0);
  expect(screen.getByText("Nobody is here yet.")).toBeTruthy();
  expect(spaces.watch).toHaveBeenCalledWith("sp_1");
  expect(titles.set).toHaveBeenCalledWith("tab_1", "Lounge");
  unmount();
  expect(spaces.unwatch).toHaveBeenCalled();
});

it("counts the people in the channel", () => {
  spaces.count = 1;
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  expect(screen.getByText("One person is here.")).toBeTruthy();
  cleanup();
  spaces.count = 3;
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  expect(screen.getByText("3 people are here.")).toBeTruthy();
});

it("names an unknown channel plainly", () => {
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_9" />);
  expect(screen.getAllByText("Voice channel").length).toBeGreaterThan(0);
});

it("joins muted with the camera on as set in the lobby", async () => {
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  fireEvent.click(screen.getByRole("button", { name: "Turn camera on" }));
  await waitFor(() => expect(lk.track.attach).toHaveBeenCalled());
  fireEvent.click(screen.getByRole("button", { name: "Join" }));
  expect(voice.join).toHaveBeenCalledWith(
    { spaceId: "sp_1", channelId: "ch_1", name: "Lounge" },
    "me",
    {
      video: true,
      muted: true,
    },
  );
  await waitFor(() => expect(lk.track.stop).toHaveBeenCalled());
  expect(lk.track.detach).toHaveBeenCalled();
});

it("says so when the camera preview can't start", async () => {
  lk.create.mockRejectedValue(new Error("busy"));
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  fireEvent.click(screen.getByRole("button", { name: "Turn camera on" }));
  await waitFor(() =>
    expect(ui.notify).toHaveBeenCalledWith({
      message: "The camera couldn’t be turned on.",
      tone: "error",
    }),
  );
});

it("stops a camera that started after the preview closed", async () => {
  let made!: (track: typeof lk.track) => void;
  lk.create.mockReturnValue(new Promise((resolve) => (made = resolve)));
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  fireEvent.click(screen.getByRole("button", { name: "Turn camera on" }));
  await waitFor(() => expect(lk.create).toHaveBeenCalled());
  fireEvent.click(screen.getByRole("button", { name: "Turn camera off" }));
  made(lk.track);
  await waitFor(() => expect(lk.track.stop).toHaveBeenCalled());
  expect(lk.track.attach).not.toHaveBeenCalled();
});

it("can't join before the account is known", () => {
  account.id = undefined;
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  expect((screen.getByRole("button", { name: "Join" }) as HTMLButtonElement).disabled).toBe(true);
});

it("shows the call itself once you are in this channel", () => {
  render(<VoiceChannelPage spaceId="sp_1" channelId="ch_1" />);
  act(() =>
    useCallStore.setState({
      active: {
        place: { kind: "voice", spaceId: "sp_1", channelId: "ch_1", name: "Lounge" },
        room: "voice-sp_1-ch_1",
        video: false,
        key: new Uint8Array(32),
        state: "live",
        caller: true,
        answered: true,
      },
    }),
  );
  expect(screen.getByText("call stage")).toBeTruthy();
});
