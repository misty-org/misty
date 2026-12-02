import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  cachedRequest: vi.fn(),
}));

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: mocks.apiRequest,
}));
vi.mock("@/api/cache/cached_request", () => ({ cachedRequest: mocks.cachedRequest }));

import { APIRequestError, HttpRequestError } from "@/api/client";
import { SpaceRequestError, spaceRequest, spacesAPI } from "./api";
import { isInaccessibleSpaceError } from "./access_errors";
import { isSpaceReferenceOnly, setSpaceReferenceOnly } from "./connectivity";
import { fetchPicture } from "./fetch_picture";
import { spacePersonalItemsAPI } from "./personal_items";

type Sent = { path: string; method: string; body: unknown };

const sent = (): Sent[] =>
  mocks.apiRequest.mock.calls.map(([path, init]) => {
    const request = (init ?? {}) as RequestInit;
    let body: unknown = request.body;
    if (typeof body === "string") body = JSON.parse(body);
    return { path: path as string, method: request.method ?? "GET", body };
  });

const last = () => sent().at(-1)!;

beforeEach(() => {
  mocks.apiRequest.mockReset();
  mocks.apiRequest.mockResolvedValue({});
  mocks.cachedRequest.mockReset();
  setSpaceReferenceOnly(false);
});

afterEach(() => {
  setSpaceReferenceOnly(false);
});

describe("spaceRequest", () => {
  it("serves a cached answer first when asked", async () => {
    mocks.cachedRequest.mockResolvedValue({ spaces: [] });
    const onCached = vi.fn();
    await spacesAPI.snapshot(onCached);
    expect(mocks.cachedRequest).toHaveBeenCalledWith("/spaces", { onCached, init: {} });
    expect(mocks.apiRequest).not.toHaveBeenCalled();
  });

  it("turns the server's refusals into Space errors with plain words", async () => {
    mocks.apiRequest.mockRejectedValue(
      new APIRequestError("raw", 403, "forbidden", '{"code":"forbidden"}'),
    );
    const error = await spaceRequest("/spaces/s").catch((cause: unknown) => cause);
    expect(error).toBeInstanceOf(SpaceRequestError);
    expect(error).toMatchObject({
      status: 403,
      code: "forbidden",
      message: "You no longer have access to this Space.",
    });
    expect(isInaccessibleSpaceError(error)).toBe(true);
    expect(isInaccessibleSpaceError(new Error("x"))).toBe(false);
  });

  it("goes into reference mode when the server can't be reached", async () => {
    mocks.apiRequest.mockRejectedValue(new HttpRequestError("/spaces", new Error("offline")));
    await expect(spaceRequest("/spaces")).rejects.toThrow();
    expect(isSpaceReferenceOnly()).toBe(true);
    await expect(spacesAPI.leave("s1")).rejects.toMatchObject({ code: "offline_reference_only" });
    mocks.apiRequest.mockResolvedValue({});
    await expect(spacesAPI.realtimeTicket(4)).resolves.toEqual({});
    expect(last()).toEqual({ path: "/realtime/tickets", method: "POST", body: { after: 4 } });
  });
});

describe("Space requests", () => {
  it.each([
    [() => spacesAPI.people(), "GET", "/me/space-people", undefined],
    [() => spacesAPI.invitationPreview("t/1"), "GET", "/space-invitations/t%2F1", undefined],
    [() => spacesAPI.redeemInvitation("t1"), "POST", "/space-invitations/t1", { accept: true }],
    [() => spacesAPI.rename("s1", "Lab"), "PATCH", "/spaces/s1", { name: "Lab" }],
    [() => spacesAPI.delete("s1", "Lab"), "DELETE", "/spaces/s1", { confirmation: "Lab" }],
    [() => spacesAPI.removeSpacePicture("s1"), "DELETE", "/spaces/s1/avatar", undefined],
    [
      () => spacesAPI.resolve("s1", "n1", "open"),
      "POST",
      "/spaces/s1/nodes/n1/resolve",
      { disposition: "open" },
    ],
    [() => spacesAPI.invite("s1", "a@b.c"), "POST", "/spaces/s1/invitations", { email: "a@b.c" }],
    [() => spacesAPI.inviteFriend("s1", "u1"), "POST", "/spaces/s1/invitations", { user_id: "u1" }],
    [() => spacesAPI.pendingInvitations("s1"), "GET", "/spaces/s1/invitations", undefined],
    [
      () => spacesAPI.resendInvitation("s1", "i1"),
      "POST",
      "/spaces/s1/invitations/i1/resend",
      undefined,
    ],
    [
      () => spacesAPI.revokeInvitation("s1", "i1"),
      "DELETE",
      "/spaces/s1/invitations/i1",
      undefined,
    ],
    [() => spacesAPI.respondInvite("i1", true), "POST", "/spaces/invitations/i1/accept", undefined],
    [
      () => spacesAPI.respondInvite("i1", false),
      "POST",
      "/spaces/invitations/i1/decline",
      undefined,
    ],
    [() => spacesAPI.removeMember("s1", "u1"), "DELETE", "/spaces/s1/members/u1", undefined],
    [() => spacesAPI.leave("s1"), "POST", "/spaces/s1/leave", undefined],
    [() => spacesAPI.transfer("s1", "u1"), "POST", "/spaces/s1/transfer", { user_id: "u1" }],
    [
      () => spacesAPI.createRole("s1", { name: "Mods" }),
      "POST",
      "/spaces/s1/roles",
      { name: "Mods" },
    ],
    [
      () => spacesAPI.updateRole("s1", "r1", { color: "#fff" }),
      "PATCH",
      "/spaces/s1/roles/r1",
      { color: "#fff" },
    ],
    [() => spacesAPI.deleteRole("s1", "r1"), "DELETE", "/spaces/s1/roles/r1", undefined],
    [
      () => spacesAPI.setMemberRoles("s1", "u1", ["r1"]),
      "PUT",
      "/spaces/s1/members/u1/roles",
      { role_ids: ["r1"] },
    ],
    [
      () => spacesAPI.setChannelOverwrites("s1", "c1", []),
      "PUT",
      "/spaces/s1/conversations/c1/overwrites",
      { overwrites: [] },
    ],
    [() => spacesAPI.conversations("s1"), "GET", "/spaces/s1/conversations", undefined],
    [
      () => spacesAPI.createConversation("s1", "Lounge", { voice: true, categoryId: "cat" }),
      "POST",
      "/spaces/s1/conversations",
      { title: "Lounge", voice: true, category_id: "cat" },
    ],
    [
      () => spacesAPI.createConversation("s1", "Chat"),
      "POST",
      "/spaces/s1/conversations",
      { title: "Chat" },
    ],
    [
      () => spacesAPI.placeConversation("s1", "c1", null, "c0"),
      "PUT",
      "/spaces/s1/conversations/c1/place",
      { category_id: "", after_id: "c0" },
    ],
    [
      () => spacesAPI.createCategory("s1", "Work"),
      "POST",
      "/spaces/s1/categories",
      { name: "Work" },
    ],
    [
      () => spacesAPI.updateCategory("s1", "k1", { name: "Play", afterId: null }),
      "PATCH",
      "/spaces/s1/categories/k1",
      { name: "Play", after_id: "" },
    ],
    [() => spacesAPI.updateCategory("s1", "k1", {}), "PATCH", "/spaces/s1/categories/k1", {}],
    [() => spacesAPI.deleteCategory("s1", "k1"), "DELETE", "/spaces/s1/categories/k1", undefined],
    [() => spacesAPI.openDirectMessage("u1"), "POST", "/dms", { user_id: "u1" }],
    [() => spacesAPI.directMessages(), "GET", "/dms", undefined],
    [
      () => spacesAPI.addConversationMembers("s1", "c1", ["u1"]),
      "POST",
      "/spaces/s1/conversations/c1/members",
      { user_ids: ["u1"] },
    ],
    [
      () => spacesAPI.leaveConversation("s1", "c1"),
      "DELETE",
      "/spaces/s1/conversations/c1/members/me",
      undefined,
    ],
    [
      () => spacesAPI.addConversationAgent("s1", "c1", "a1", "Scout"),
      "PUT",
      "/spaces/s1/conversations/c1/agents/a1",
      { name: "Scout" },
    ],
    [
      () => spacesAPI.removeConversationAgent("s1", "c1", "a1"),
      "DELETE",
      "/spaces/s1/conversations/c1/agents/a1",
      undefined,
    ],
    [
      () => spacesAPI.updateConversation("s1", "c1", "New"),
      "PATCH",
      "/spaces/s1/conversations/c1",
      { title: "New" },
    ],
    [
      () => spacesAPI.deleteOrClearConversation("s1", "c1"),
      "DELETE",
      "/spaces/s1/conversations/c1",
      undefined,
    ],
    [
      () => spacesAPI.markConversationRead("s1", "c1", 9),
      "POST",
      "/spaces/s1/conversations/c1/read",
      { seq: 9 },
    ],
    [
      () => spacesAPI.conversationMessages("s1", "c1", 30),
      "GET",
      "/spaces/s1/conversations/c1/messages?before=30&limit=50",
      undefined,
    ],
    [
      () => spacesAPI.updateConversationMessage("s1", "c1", "m1", [{ type: "text", text: "hi" }]),
      "PUT",
      "/spaces/s1/conversations/c1/messages/m1",
      { content: [{ type: "text", text: "hi" }], artifact_ids: [] },
    ],
    [
      () => spacesAPI.deleteConversationMessage("s1", "c1", "m1"),
      "DELETE",
      "/spaces/s1/conversations/c1/messages/m1",
      undefined,
    ],
    [() => spacesAPI.messages("s1"), "GET", "/spaces/s1/messages?before=0&limit=50", undefined],
    [
      () => spacesAPI.threadReplies("s1", "root", 5),
      "GET",
      "/spaces/s1/messages/root/replies?before=5&limit=50",
      undefined,
    ],
    [
      () => spacesAPI.markThreadRead("s1", "root"),
      "POST",
      "/spaces/s1/messages/root/thread/read",
      { seq: 0 },
    ],
    [() => spacesAPI.threads("s1"), "GET", "/spaces/s1/threads", undefined],
    [
      () => spacesAPI.updateMessage("s1", "m1", [], ["art"]),
      "PUT",
      "/spaces/s1/messages/m1",
      { content: [], artifact_ids: ["art"] },
    ],
    [() => spacesAPI.deleteMessage("s1", "m1"), "DELETE", "/spaces/s1/messages/m1", undefined],
    [
      () => spacesAPI.removeMessageReaction("s1", "m1", "x"),
      "DELETE",
      "/spaces/s1/messages/m1/reactions/x",
      undefined,
    ],
    [() => spacesAPI.markRead("s1", 3), "POST", "/spaces/s1/read", { seq: 3 }],
    [
      () => spacesAPI.pinMessage("s1", "c1", "m1"),
      "PUT",
      "/spaces/s1/conversations/c1/messages/m1/pin",
      undefined,
    ],
    [
      () => spacesAPI.unpinMessage("s1", "", "m1"),
      "DELETE",
      "/spaces/s1/messages/m1/pin",
      undefined,
    ],
    [() => spacesAPI.nodes("s1"), "GET", "/spaces/s1/nodes", undefined],
    [() => spacePersonalItemsAPI.list("s1"), "GET", "/spaces/s1/item-state", undefined],
    [
      () => spacePersonalItemsAPI.update("s1", "note:1", { favorite: true }),
      "PATCH",
      "/spaces/s1/item-state",
      { item_key: "note:1", favorite: true },
    ],
  ] as const)("sends %#", async (send, method, path, body) => {
    await send();
    expect(last()).toEqual({ path, method, body });
  });

  it("sends a message with what goes with it", async () => {
    await spacesAPI.sendMessage(
      "s1",
      [{ type: "text", text: "hi" }],
      ["art"],
      ["att"],
      "r",
      "n",
      "t",
    );
    expect(last().body).toEqual({
      content: [{ type: "text", text: "hi" }],
      artifact_ids: ["art"],
      attachment_ids: ["att"],
      reply_to_message_id: "r",
      thread_root_id: "t",
      client_nonce: "n",
    });
    await spacesAPI.sendConversationMessage("s1", "c1", [], [], [], "", "", "voice");
    expect(last()).toMatchObject({
      path: "/spaces/s1/conversations/c1/messages",
      method: "POST",
      body: { input_modality: "voice" },
    });
  });

  it("reads roles and pins whether they come bare or wrapped", async () => {
    mocks.apiRequest.mockResolvedValueOnce([{ id: "r1" }]);
    await expect(spacesAPI.roles("s1")).resolves.toEqual([{ id: "r1" }]);
    mocks.apiRequest.mockResolvedValueOnce({ roles: [{ id: "r2" }] });
    await expect(spacesAPI.reorderRoles("s1", ["r2"])).resolves.toEqual([{ id: "r2" }]);
    expect(last()).toEqual({
      path: "/spaces/s1/roles/order",
      method: "PUT",
      body: { role_ids: ["r2"] },
    });
    mocks.apiRequest.mockResolvedValueOnce(null);
    await expect(spacesAPI.roles("s1")).resolves.toEqual([]);
    mocks.apiRequest.mockResolvedValueOnce({});
    await expect(spacesAPI.pinnedMessages("s1", "c1")).resolves.toEqual([]);
    mocks.apiRequest.mockResolvedValueOnce({ messages: [{ id: "m1" }] });
    await expect(spacesAPI.pinnedMessages("s1", "")).resolves.toEqual([{ id: "m1" }]);
    expect(last().path).toBe("/spaces/s1/pins");
  });

  it("uploads a Space's picture as a PNG", async () => {
    const png = new Blob(["png"], { type: "image/png" });
    await spacesAPI.setSpacePicture("s1", png);
    const [path, init] = mocks.apiRequest.mock.calls[0]! as [string, RequestInit];
    expect(path).toBe("/spaces/s1/avatar");
    expect(init).toMatchObject({
      method: "PUT",
      body: png,
      headers: { "Content-Type": "image/png" },
    });
  });
});

describe("fetchPicture", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("fetches a picture by its address and names it from the path", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({ ok: true, blob: async () => new Blob(["x"], { type: "image/png" }) })),
    );
    const file = await fetchPicture("https://pics.test/a/cat.png");
    expect(file.name).toBe("cat.png");
    expect(file.type).toBe("image/png");
  });

  it("refuses what isn't a picture or couldn't be fetched", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({ ok: false, status: 404 })),
    );
    await expect(fetchPicture("https://pics.test/x")).rejects.toThrow("(404)");
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => ({ ok: true, blob: async () => new Blob(["x"], { type: "text/html" }) })),
    );
    await expect(fetchPicture("https://pics.test/")).rejects.toThrow(
      "that address isn't a picture",
    );
  });
});
