import { afterEach, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ callToken: vi.fn() }));
vi.mock("./call_api", () => ({ callAPI: api }));

import { checkCallRoom } from "./call_room";

afterEach(() => {
  api.callToken.mockReset();
  vi.useRealTimers();
});

it("lists who is already in the room and keeps the prefetched token", async () => {
  api.callToken.mockResolvedValue({ token: "t", url: "u", room: "r", people: ["ana", 3, "ben"] });
  await expect(checkCallRoom("dm:1")).resolves.toEqual({
    full: false,
    token: "t",
    url: "u",
    people: ["ana", "ben"],
  });
  expect(api.callToken).toHaveBeenCalledWith("dm:1");
});

it("says nothing of people when the server doesn't", async () => {
  api.callToken.mockResolvedValue({ token: "t", url: "u", room: "r" });
  await expect(checkCallRoom("dm:1")).resolves.toEqual({ full: false, token: "t", url: "u" });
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
