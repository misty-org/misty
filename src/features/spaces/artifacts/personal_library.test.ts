import { beforeEach, describe, expect, it, vi } from "vitest";
import { libraryAPI, type CopyRequest, type CopyReview, type NamedGrant } from "./personal_library";

const api = vi.hoisted(() => ({ request: vi.fn(), blob: vi.fn(), announce: vi.fn() }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: api.request }));
vi.mock("@/features/spaces/api/artifacts", () => ({}));
vi.mock("@/features/spaces/api/protected_download", () => ({ fetchProtectedBlob: api.blob }));
vi.mock("./artifact_events", () => ({ announceArtifact: api.announce }));
vi.mock("@/api/realtime/realtime_extras", () => ({}));

describe("My Library", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });
  const request: CopyRequest = {
    source: { kind: "personal", id: "source", version: 2 },
    destination: "space",
    nonce: "stable-nonce",
  };
  const review: CopyReview = {
    name: "notes.txt",
    mime: "text/plain",
    size: 24,
    version: 2,
    confirmation: "review-token",
    destination: { name: "Team", id: "space", audience: "Everyone in Team" },
  };
  it("requires a review of the selected Space and version", async () => {
    await expect(libraryAPI.copy({ ...request, destination: "other" }, review)).rejects.toThrow();
    await expect(libraryAPI.copy(request, { ...review, version: 1 })).rejects.toThrow();
    await expect(libraryAPI.copy(request, { ...review, confirmation: "" })).rejects.toThrow();
    expect(api.request).not.toHaveBeenCalled();
  });
  it("commits the reviewed request with its nonce and announces the independent copy", async () => {
    const copy = { id: "copy", space_id: "space" };
    api.request.mockResolvedValueOnce(review).mockResolvedValueOnce(copy);
    await libraryAPI.copy(request, await libraryAPI.review(request));
    expect(api.request).toHaveBeenCalledWith("/library/copies", {
      method: "POST",
      body: JSON.stringify({ ...request, confirmation: review.confirmation }),
    });
    expect(api.announce).toHaveBeenCalledWith(copy);
  });
  it("pins a share by version and revokes only that grant", async () => {
    await libraryAPI.grant("file", " @ana ", 2);
    expect(api.request).toHaveBeenCalledWith("/library/personal/file/grants", {
      method: "POST",
      body: JSON.stringify({ username: "ana", pinned_version: 2 }),
    });
    await libraryAPI.revoke("grant");
    expect(api.request).toHaveBeenCalledWith("/library/grants/grant", { method: "DELETE" });
  });
  it("reads shared content through the grant without a client-selected version", async () => {
    const file: NamedGrant = {
      id: "grant",
      name: "notes.txt",
      mime: "text/plain",
      size: 24,
      version: 2,
      pinned: true,
      owner_name: "Ana",
      recipient_name: "Bob",
    };
    const { signal } = new AbortController();
    await libraryAPI.content(file, 3, signal);
    expect(api.blob).toHaveBeenCalledWith("/library/shared/grant/content", {
      cache: "no-store",
      signal,
    });
  });
});

describe("timed Library grants", () => {
  beforeEach(() => vi.clearAllMocks());
  it.each([3600, 86400, 604800, 2592000])(
    "creates a bounded grant for %d seconds without using the legacy endpoint",
    async (ttl) => {
      await libraryAPI.grant("a/b", " @ana ", 0, ttl);
      expect(api.request).toHaveBeenCalledExactlyOnceWith(
        "/library/personal/a%2Fb/grants/expiring",
        {
          method: "POST",
          body: JSON.stringify({ username: "ana", pinned_version: 0, ttl_seconds: ttl }),
        },
      );
    },
  );
  it("does not silently grant permanent access when a server lacks expiring grants", async () => {
    api.request.mockRejectedValueOnce(Error("unsupported"));
    await expect(libraryAPI.grant("doc", "@ana", 3, 3600)).rejects.toThrow("unsupported");
    expect(api.request).toHaveBeenCalledExactlyOnceWith("/library/personal/doc/grants/expiring", {
      method: "POST",
      body: JSON.stringify({ username: "ana", pinned_version: 3, ttl_seconds: 3600 }),
    });
  });
  it("updates expiry separately from revocation, and only passes zero for an explicit removal", async () => {
    await libraryAPI.grantExpiry("id/1", 3600);
    await libraryAPI.grantExpiry("id/1", 0);
    expect(api.request.mock.calls).toEqual(
      [3600, 0].map((ttl_seconds) => [
        "/library/grants/id%2F1",
        { method: "PATCH", body: JSON.stringify({ ttl_seconds }) },
      ]),
    );
  });
  it.each([-1, 1, 3601, Number.NaN, Infinity])(
    "rejects unsupported durations before sharing",
    (ttl) => {
      expect(() => libraryAPI.grant("f", "@ana", 0, ttl)).toThrow();
      expect(() => libraryAPI.grantExpiry("id", ttl)).toThrow();
      expect(api.request).not.toHaveBeenCalled();
    },
  );
});
