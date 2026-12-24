import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Backend from "@/native";

const accountSession = vi.hoisted(() => ({ transitioning: false, generation: 0 }));

vi.mock("@/features/account", () => ({
  isAccountSessionTransitioning: () => accountSession.transitioning,
  readAccountSessionGeneration: () => accountSession.generation,
  readAccountAuthToken: vi.fn().mockResolvedValue("signed-in-token"),
}));

vi.mock("@/native", async (importOriginal) => ({
  ...(await importOriginal<typeof Backend>()),
  appSnapshot: vi.fn().mockRejectedValue(new Error("not running in Tauri")),
}));

import { spaceErrorMessage, spaceRequest, spacesAPI } from "@/features/spaces/api/api";
import { configureAPISession } from "@/api/client/session";
import { isSpaceReferenceOnly, setSpaceReferenceOnly } from "@/features/spaces/api/connectivity";
import { fileNameFromPath, maxWebviewUploadBytes } from "@/features/spaces/api/library_upload";

beforeEach(() => {
  accountSession.transitioning = false;
  accountSession.generation = 0;
  configureAPISession({
    isTransitioning: () => accountSession.transitioning,
    readGeneration: () => accountSession.generation,
    readToken: async () => "signed-in-token",
  });
  setSpaceReferenceOnly(false);
});

describe("fileNameFromPath", () => {
  it("keeps the selected filename for Unix and Windows paths", () => {
    expect(fileNameFromPath("/Users/misty/Pictures/library photo.jpg")).toBe("library photo.jpg");
    expect(fileNameFromPath("C:\\Users\\misty\\Pictures\\library photo.jpg")).toBe(
      "library photo.jpg",
    );
  });
});

describe("spaceErrorMessage", () => {
  it("explains a remote device refusal without displaying the JSON response", () => {
    expect(spaceErrorMessage("remote_control_off", '{"code":"remote_control_off"}')).toBe(
      "Remote control is off on the selected device. Choose another device or run it here.",
    );
  });

  it("does not expose raw provider OAuth errors to members", () => {
    expect(
      spaceErrorMessage(
        "provider_not_configured",
        '{"code":"provider_not_configured","provider":"google"}',
      ),
    ).toBe("This provider’s sign-in is not available on the current Misty server.");
  });

  it("never shows the server's bare answer", () => {
    expect(spaceErrorMessage("something_new", '{"code":"something_new"}')).toBe(
      "The Misty request failed.",
    );
    expect(
      spaceErrorMessage("something_new", '{"code":"something_new","message":"Not now."}'),
    ).toBe("Not now.");
  });

  it("distinguishes personal and Space quota reasons while keeping legacy codes", () => {
    expect(
      spaceErrorMessage(
        "owner_storage_quota_exceeded",
        JSON.stringify({ reason: "personal_storage_limit_reached" }),
      ),
    ).toContain("Your personal storage is full");
    expect(
      spaceErrorMessage(
        "owner_storage_quota_exceeded",
        JSON.stringify({ reason: "space_storage_limit_reached" }),
      ),
    ).toContain("Your cloud storage is full");
  });

  it("keeps the owned-Space limit message plan-neutral", () => {
    const message = spaceErrorMessage("space_ownership_limit_reached", "fallback");
    expect(message).toContain("this server’s owned Space limit");
    expect(message).not.toContain("plan");
    expect(message).not.toContain("three Spaces");
  });
});

describe("spaceRequest account isolation", () => {
  it("blocks writes without touching the network while Spaces are unavailable", async () => {
    setSpaceReferenceOnly(true);
    const fetchMock = vi.spyOn(globalThis, "fetch");

    await expect(
      spaceRequest("/spaces/space-1/messages", { method: "POST", body: "{}" }),
    ).rejects.toMatchObject({
      status: 503,
      code: "offline_reference_only",
    });
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("locks Spaces after a network failure", async () => {
    vi.spyOn(globalThis, "fetch").mockRejectedValue(new TypeError("Failed to fetch"));

    await expect(spaceRequest("/spaces")).rejects.toThrow("Failed to fetch");
    expect(isSpaceReferenceOnly()).toBe(true);
  });

  it("reuses a creation key after a transient failure and clears it after success", async () => {
    const created = {
      space: {
        id: "space-1",
        security_domain_id: "domain-1",
        owner_user_id: "owner-1",
        name: "Research group",
        role: "owner",
        member_count: 1,
        pending_count: 0,
        is_shared: false,
        permissions: {},
        created_at: "2026-07-26T00:00:00Z",
        updated_at: "2026-07-26T00:00:00Z",
      },
      setup: {
        selected_providers: ["google"],
        completed_providers: [],
        pending_providers: ["google"],
      },
    };
    const fetchMock = vi
      .spyOn(globalThis, "fetch")
      .mockResolvedValueOnce(
        new Response(JSON.stringify({ code: "temporary_failure" }), {
          status: 503,
          headers: { "Content-Type": "application/json" },
        }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(created), {
          status: 201,
          headers: { "Content-Type": "application/json" },
        }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(created), {
          status: 201,
          headers: { "Content-Type": "application/json" },
        }),
      );
    const request: Parameters<typeof spacesAPI.create>[0] = {
      name: "Research group",
    };

    await expect(spacesAPI.create(request)).rejects.toMatchObject({ status: 503 });
    await expect(spacesAPI.create(request)).resolves.toEqual(created);
    await expect(spacesAPI.create(request)).resolves.toEqual(created);

    const calls = fetchMock.mock.calls;
    const firstInit = calls[0]?.[1] as RequestInit;
    const retryInit = calls[1]?.[1] as RequestInit;
    const afterSuccessInit = calls[2]?.[1] as RequestInit;
    const firstKey = new Headers(firstInit.headers).get("Idempotency-Key");
    expect(firstKey).toBeTruthy();
    expect(new Headers(retryInit.headers).get("Idempotency-Key")).toBe(firstKey);
    expect(new Headers(afterSuccessInit.headers).get("Idempotency-Key")).not.toBe(firstKey);
    expect(JSON.parse(String(firstInit.body))).toEqual(request);
  });

  it("blocks Space requests before network usage during an account switch", async () => {
    accountSession.transitioning = true;
    const fetchMock = vi.spyOn(globalThis, "fetch");

    await expect(spaceRequest("/spaces")).rejects.toMatchObject({
      message: "Wait for the account switch to finish.",
      status: 409,
    });
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("rejects an old-account response that lands after the account generation changes", async () => {
    let releaseResponse!: (response: Response) => void;
    const fetchMock = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(() => new Promise<Response>((resolve) => (releaseResponse = resolve)));
    const request = spaceRequest("/spaces");
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledOnce());

    accountSession.generation += 1;
    releaseResponse(
      new Response(JSON.stringify({ spaces: [] }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    await expect(request).rejects.toMatchObject({ code: "account_changed", status: 409 });
  });

  it("rejects protected Space content whose body completes after an account switch", async () => {
    let releaseBlob!: (blob: Blob) => void;
    const fetchMock = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      headers: new Headers(),
      blob: () => new Promise<Blob>((resolve) => (releaseBlob = resolve)),
    } as Response);
    const request = spacesAPI.attachmentContent("space-a", "attachment-a");
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledOnce());

    accountSession.generation += 1;
    releaseBlob(new Blob(["private account A data"]));

    await expect(request).rejects.toMatchObject({ code: "account_changed", status: 409 });
  });

  it("rejects oversized local uploads before buffering their body", async () => {
    const readBody = vi.fn();
    vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      headers: new Headers({ "content-length": String(maxWebviewUploadBytes + 1) }),
      blob: readBody,
    } as unknown as Response);

    await expect(
      spacesAPI.uploadLibraryPath("space-a", "/tmp/too-large.mov", "attachment"),
    ).rejects.toThrow("limited to 10 MB");
    expect(readBody).not.toHaveBeenCalled();
  });

  it("sends emoji reaction writes to encoded message reaction endpoints", async () => {
    const saved = {
      seq: 1,
      id: "message-a",
      space_id: "space-a",
      sender_user_id: "user-a",
      sender_name: "Misty",
      sender_kind: "person",
      content: [{ type: "text", text: "Nice work" }],
      artifacts: [],
      reactions: [{ emoji: "👍", count: 1, reacted_by_me: true }],
      created_at: "2026-07-26T00:00:00Z",
    };
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(() =>
      Promise.resolve(
        new Response(JSON.stringify(saved), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    );

    await expect(spacesAPI.addMessageReaction("space-a", "message-a", "👍")).resolves.toEqual(
      saved,
    );
    await spacesAPI.removeConversationMessageReaction(
      "space-a",
      "conversation-a",
      "message-a",
      "❤️",
    );

    expect(fetchMock.mock.calls[0]?.[0]).toBe(
      "https://dev-api.mistysys.com/v1/spaces/space-a/messages/message-a/reactions/%F0%9F%91%8D",
    );
    expect((fetchMock.mock.calls[0]?.[1] as RequestInit).method).toBe("PUT");
    expect(fetchMock.mock.calls[1]?.[0]).toBe(
      "https://dev-api.mistysys.com/v1/spaces/space-a/conversations/conversation-a/messages/message-a/reactions/%E2%9D%A4%EF%B8%8F",
    );
    expect((fetchMock.mock.calls[1]?.[1] as RequestInit).method).toBe("DELETE");
  });
});
