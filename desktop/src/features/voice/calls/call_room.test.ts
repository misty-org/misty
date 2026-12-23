import { afterEach, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ callToken: vi.fn() }));
vi.mock("@misty/work/calls/call_api", () => ({ callAPI: api }));

import { checkCallRoom } from "@misty/work/calls/call_room";

afterEach(() => {
  api.callToken.mockReset();
  vi.useRealTimers();
});

it("keeps the prefetched token and video limit", async () => {
  api.callToken.mockResolvedValue({ token: "t", url: "u", room: "r", max_video_height: 720 });
  await expect(checkCallRoom("dm:1")).resolves.toEqual({
    full: false,
    token: "t",
    url: "u",
    max_video_height: 720,
  });
  expect(api.callToken).toHaveBeenCalledWith("dm:1");
});

it("says the room is full only for that error", async () => {
  api.callToken.mockRejectedValueOnce({ code: "room_full" });
  await expect(checkCallRoom("dm:1")).resolves.toEqual({ full: true });
  api.callToken.mockRejectedValueOnce(new Error("offline"));
  await expect(checkCallRoom("dm:1")).resolves.toEqual({ full: false });
});

it("gives up waiting after five seconds", async () => {
  vi.useFakeTimers();
  api.callToken.mockReturnValue(new Promise(() => undefined));
  const check = checkCallRoom("dm:1");
  await vi.advanceTimersByTimeAsync(5_000);
  await expect(check).resolves.toEqual({ full: false });
});
