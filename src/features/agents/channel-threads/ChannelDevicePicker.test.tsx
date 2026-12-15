import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { deviceIcons } from "@misty/ui";
import { dispatchRealtimeExtra } from "@/api/realtime/realtime_extras";
import { channelHostingAPI, useChannelDevicesStore, type ChannelDevice } from "./channel_hosting";
import { useChannelDevicePicker } from "./ChannelDevicePicker";

vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": "local" }),
}));

const mac: ChannelDevice = {
  id: "local",
  name: "Mac",
  owner_user_id: "me",
  owner_name: "Me",
  platform: "macos",
  online: true,
  take_runs: false,
  hosting_mode: "supervised",
  ready: true,
  is_default: false,
  is_own: true,
};
const other = { ...mac, id: "other", name: "Studio" };

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  useChannelDevicesStore.setState(useChannelDevicesStore.getInitialState(), true);
});

it("detects this Mac after engine startup and keeps a manual selection on refresh", async () => {
  vi.useFakeTimers();
  const devices = vi
    .spyOn(channelHostingAPI, "devices")
    .mockResolvedValueOnce({
      devices: [other, { ...mac, ready: false, reason: "engine_not_ready" }],
    })
    .mockResolvedValue({ devices: [other, mac] });
  const { result } = renderHook(() =>
    useChannelDevicePicker({ spaceId: "space", channelId: "channel" }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(result.current?.label).toBe("Choose device");
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1500);
  });
  expect(result.current?.label).toBe("Mac");
  expect(result.current?.icon).toBe(deviceIcons.mac);
  await act(async () => {
    useChannelDevicesStore.getState().setPicked("channel", other.id);
    dispatchRealtimeExtra({ type: "device.presence" });
  });
  expect(devices).toHaveBeenCalledTimes(3);
  expect(result.current?.label).toBe("Studio");
});
