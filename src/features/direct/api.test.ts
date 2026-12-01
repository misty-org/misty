import { beforeEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({
  spaceRequest: vi.fn(),
  fetchProtectedBlob: vi.fn(),
}));
vi.mock("@/features/spaces", () => spaces);

import { directApi } from "./api";

const sent = () => spaces.spaceRequest.mock.calls.at(-1) as [string, RequestInit | undefined];
const body = () => JSON.parse(String(sent()[1]?.body));

describe("direct api", () => {
  beforeEach(() => {
    spaces.spaceRequest.mockReset();
    spaces.spaceRequest.mockResolvedValue({});
    spaces.fetchProtectedBlob.mockReset();
  });

  it("sends a friend request by username and answers requests by person", async () => {
    await directApi.sendFriendRequest("ana");
    expect(sent()[0]).toBe("/friends/requests");
    expect(sent()[1]?.method).toBe("POST");
    expect(body()).toEqual({ username: "ana" });

    await directApi.acceptFriendRequest("u/1");
    expect(sent()).toEqual(["/friends/requests/u%2F1/accept", { method: "POST" }]);
    await directApi.removeFriendRequest("u1");
    expect(sent()).toEqual(["/friends/requests/u1", { method: "DELETE" }]);
    await directApi.clearIncomingRequests();
    expect(sent()).toEqual(["/friends/requests", { method: "DELETE" }]);
  });

  it("removes, blocks and unblocks people", async () => {
    await directApi.unfriend("u1");
    expect(sent()).toEqual(["/friends/u1", { method: "DELETE" }]);
    await directApi.block("u1");
    expect(sent()).toEqual(["/blocks/u1", { method: "PUT" }]);
    await directApi.unblock("u1");
    expect(sent()).toEqual(["/blocks/u1", { method: "DELETE" }]);
    await directApi.friends();
    expect(sent()[0]).toBe("/friends");
  });

  it("unwraps lists the server sends inside an object", async () => {
    spaces.spaceRequest.mockResolvedValueOnce({ friends: [{ user_id: "a" }] });
    await expect(directApi.mutualFriends("u1")).resolves.toEqual([{ user_id: "a" }]);
    expect(sent()[0]).toBe("/people/u1/mutual-friends");

    spaces.spaceRequest.mockResolvedValueOnce({ spaces: [{ id: "s" }] });
    await expect(directApi.sharedSpaces("u1")).resolves.toEqual([{ id: "s" }]);

    spaces.spaceRequest.mockResolvedValueOnce({ dms: [{ id: "d" }] });
    await expect(directApi.dms()).resolves.toEqual([{ id: "d" }]);

    spaces.spaceRequest.mockResolvedValueOnce({ statuses: [{ user_id: "a" }] });
    await expect(directApi.statuses()).resolves.toEqual([{ user_id: "a" }]);

    spaces.spaceRequest.mockResolvedValueOnce({ notices: [{ id: "n" }] });
    await expect(directApi.notices()).resolves.toEqual([{ id: "n" }]);

    spaces.spaceRequest.mockResolvedValueOnce({ keys: [{ user_id: "a" }] });
    await expect(directApi.dmCallKeys("d1")).resolves.toEqual([{ user_id: "a" }]);
    expect(sent()[0]).toBe("/dms/d1/call-keys");
  });

  it("opens, renames, extends, leaves and deletes direct messages", async () => {
    await directApi.openDm("u1");
    expect(body()).toEqual({ user_id: "u1" });
    await directApi.createGroupDm(["a", "b"]);
    expect(body()).toEqual({ user_ids: ["a", "b"] });
    await directApi.addDmMembers("d1", ["c"]);
    expect(sent()[0]).toBe("/dms/d1/members");
    expect(body()).toEqual({ user_ids: ["c"] });
    await directApi.renameGroupDm("d1", "Crew");
    expect(sent()[1]?.method).toBe("PATCH");
    expect(body()).toEqual({ name: "Crew" });
    await directApi.leaveDm("d1");
    expect(sent()).toEqual(["/dms/d1/members/me", { method: "DELETE" }]);
    await directApi.deleteDm("d1");
    expect(sent()).toEqual(["/dms/d1", { method: "DELETE" }]);
    await directApi.dm("d1");
    expect(sent()[0]).toBe("/dms/d1");
  });

  it("rings a direct message with the sealed keys, defaulting to none", async () => {
    await directApi.ringDm("d1", "ringing", true, { u2: "sealed" }, "k1");
    expect(body()).toEqual({
      state: "ringing",
      video: true,
      sealed_keys: { u2: "sealed" },
      sender_key_id: "k1",
    });
    await directApi.ringDm("d1", "ended", false);
    expect(body()).toEqual({ state: "ended", video: false, sealed_keys: {}, sender_key_id: "" });
  });

  it("asks only for the status fields that changed", async () => {
    await directApi.setMyStatus({ chosen: "dnd", custom_text: "Away" }, ["chosen", "custom_text"]);
    expect(sent()[0]).toBe("/me/status?fields=chosen%2Ccustom_text");
    await directApi.setMyStatus({ chosen: "online" });
    expect(sent()[0]).toBe("/me/status");
    expect(body()).toEqual({ chosen: "online" });
    await directApi.myStatus();
    expect(sent()[0]).toBe("/me/status");
  });

  it("reaches calls, keys, privacy and notices", async () => {
    await directApi.putCallKey("k1", "pub");
    expect(body()).toEqual({ public_key: "pub" });
    await directApi.callConfig();
    expect(sent()[0]).toBe("/calls/config");
    await directApi.callToken("dm:d1");
    expect(sent()).toEqual(["/calls/dm%3Ad1/token", { method: "POST" }]);
    await directApi.moderateCall("dm:d1", "mute", "u2");
    expect(body()).toEqual({ action: "mute", person: "u2" });
    await directApi.privacy();
    expect(sent()[0]).toBe("/me/privacy");
    await directApi.setPrivacy({ friend_requests: "shared_spaces" });
    expect(body()).toEqual({ friend_requests: "shared_spaces" });
    await directApi.markNoticeSeen("n1");
    expect(sent()).toEqual(["/me/notices/n1/seen", { method: "POST" }]);
  });

  it("fetches a person's banner as a protected file", async () => {
    const blob = new Blob(["x"]);
    spaces.fetchProtectedBlob.mockResolvedValue(blob);
    await expect(directApi.personBanner("u 1")).resolves.toBe(blob);
    expect(spaces.fetchProtectedBlob).toHaveBeenCalledWith("/people/u%201/banner");
  });

  it("passes a failed request on to the caller", async () => {
    spaces.spaceRequest.mockRejectedValue(new Error("429"));
    await expect(directApi.sendFriendRequest("ana")).rejects.toThrow("429");
  });
});
