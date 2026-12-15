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
