import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  spaceRequest: vi.fn(),
  assertStableSpaceAccount: vi.fn(),
}));

import { SpaceRequestError, spaceRequest } from "./api";
import { artifactsAPI, mimeOfName } from "./artifacts";

const server = vi.mocked(spaceRequest);
const upload = vi.fn(
  async (_url: string, _init: RequestInit) =>
    new Response(null, { status: 200, headers: { ETag: '"etag-1"' } }),
);

type Call = { path: string; method: string; body: Record<string, unknown> };

function calls(): Call[] {
  return server.mock.calls.map(([path, init]) => ({
    path,
    method: init?.method ?? "GET",
    body: init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {},
  }));
}

function answer(route: (call: Call) => unknown) {
  server.mockImplementation(async (path, init) =>
    route({
      path,
      method: init?.method ?? "GET",
      body: init?.body ? JSON.parse(String(init.body)) : {},
    }),
  );
}

const sha256 = async (text: string) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))),
    (value) => value.toString(16).padStart(2, "0"),
  ).join("");

beforeEach(() => {
  server.mockReset();
  upload.mockClear();
  vi.stubGlobal("fetch", upload);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("saving artifacts", () => {
  it("uploads the bytes, then makes the artifact with its tags", async () => {
    answer((call) => {
      if (call.path.endsWith("/uploads"))
        return { upload_id: "up-1", single: { url: "https://bucket.test/put", headers: {} } };
      if (call.path.endsWith("/complete")) return {};
      return { id: call.body.id, name: call.body.name };
    });

    await artifactsAPI.create("team", "report.pdf", new TextEncoder().encode("hello"), {
      agent_id: "scout",
      thread_id: "t1",
    });

    const [start, complete, made] = calls();
    expect(start).toMatchObject({
      path: "/spaces/team/artifacts/uploads",
      method: "POST",
      body: { sha256: await sha256("hello"), size: 5 },
    });
    expect(upload).toHaveBeenCalledTimes(1);
    expect(upload.mock.calls[0]![0]).toBe("https://bucket.test/put");
    expect(complete?.path).toBe("/spaces/team/artifacts/uploads/up-1/complete");
    expect(made).toMatchObject({
      path: "/spaces/team/artifacts",
      method: "POST",
      body: {
        name: "report.pdf",
        mime: "application/pdf",
        upload_id: "up-1",
        agent_id: "scout",
        thread_id: "t1",
      },
    });
    expect(String(made?.body.id)).toMatch(/^art_/);
  });

  it("skips the upload when the server already has the same bytes", async () => {
    answer((call) =>
      call.path.endsWith("/uploads") ? { upload_id: "up-known", present: true } : {},
    );
    await artifactsAPI.saveVersion("team", "art_1", new Blob(["same bytes"]));
    expect(upload).not.toHaveBeenCalled();
    expect(calls().map((call) => call.path)).toEqual([
      "/spaces/team/artifacts/uploads",
      "/spaces/team/artifacts/art_1/versions",
    ]);
    expect(calls()[1]!.body).toEqual({ upload_id: "up-known" });
  });

  it("uploads a big file in parts and completes it with every part's tag", async () => {
    answer((call) =>
      call.path.endsWith("/uploads")
        ? {
            upload_id: "up-big",
            multipart: {
              part_size: 4,
              parts: [
                { number: 1, url: "https://bucket.test/1" },
                { number: 2, url: "https://bucket.test/2" },
                { number: 3, url: "https://bucket.test/3" },
              ],
            },
          }
        : {},
    );
    upload.mockImplementation(
      async (url: string) =>
        new Response(null, { status: 200, headers: { ETag: `"tag-${url.slice(-1)}"` } }),
    );

    await artifactsAPI.saveVersion("team", "art_1", new Blob(["0123456789"]));

    const sizes = await Promise.all(
      upload.mock.calls.map(([, init]) => (init.body as Blob).text()),
    );
    expect(sizes).toEqual(["0123", "4567", "89"]);
    const complete = calls().find((call) => call.path.endsWith("/complete"));
    expect(complete?.body).toEqual({
      parts: [
        { number: 1, etag: "tag-1" },
        { number: 2, etag: "tag-2" },
        { number: 3, etag: "tag-3" },
      ],
    });
  });

  it("refuses an empty file before asking the server", async () => {
    await expect(artifactsAPI.saveVersion("team", "art_1", new Blob([]))).rejects.toThrow(
      "An empty file can't be saved.",
    );
    expect(server).not.toHaveBeenCalled();
  });

  it("stops when the upload itself fails", async () => {
    answer((call) =>
      call.path.endsWith("/uploads")
        ? { upload_id: "up-1", single: { url: "https://bucket.test/put" } }
        : {},
    );
    upload.mockResolvedValueOnce(new Response(null, { status: 500 }));
    await expect(artifactsAPI.saveVersion("team", "art_1", new Blob(["x"]))).rejects.toThrow(
      "The upload didn't go through. Try again.",
    );
    expect(calls().some((call) => call.path.endsWith("/versions"))).toBe(false);
  });

  it("says plainly when the Space is out of storage", async () => {
    server.mockRejectedValue(
      new SpaceRequestError("Request failed", 413, undefined, '{"error":"storage_limit"}'),
    );
    await expect(artifactsAPI.saveVersion("team", "art_1", new Blob(["x"]))).rejects.toThrow(
      "This Space is out of storage. Delete some artifacts or versions to make room.",
    );
  });

  it("says why the current version can't be deleted", async () => {
    server.mockRejectedValue(new SpaceRequestError("Conflict", 409, "current_version"));
    await expect(artifactsAPI.removeVersion("team", "art_1", 3)).rejects.toThrow(
      "The current version can't be deleted. Restore another version first.",
    );
  });

  it("passes other failures through unchanged", async () => {
    server.mockRejectedValue(new SpaceRequestError("Not found", 404, "not_found"));
    await expect(artifactsAPI.get("team", "art_1")).rejects.toThrow("Not found");
  });
});

describe("reading artifacts", () => {
  it("lists every page of a Space's artifacts with the chosen filter", async () => {
    server
      .mockResolvedValueOnce({ artifacts: [{ id: "a" }, { id: "b" }], next_cursor: "c2" })
      .mockResolvedValueOnce({ artifacts: [{ id: "c" }] });

    const found = await artifactsAPI.list("team", { agent_id: "scout", thread_id: "" });

    expect(found.map((artifact) => artifact.id)).toEqual(["a", "b", "c"]);
    const [first, second] = server.mock.calls.map(([path]) => new URL(path, "https://misty.test"));
    expect(first!.searchParams.get("agent_id")).toBe("scout");
    expect(first!.searchParams.has("thread_id")).toBe(false);
    expect(first!.searchParams.has("cursor")).toBe(false);
    expect(second!.searchParams.get("cursor")).toBe("c2");
  });

  it("points at a version's content, or the current one", () => {
    expect(artifactsAPI.contentPath("team", "art 1")).toBe(
      "/spaces/team/artifacts/art%201/content",
    );
    expect(artifactsAPI.contentPath("team", "art_1", 2)).toBe(
      "/spaces/team/artifacts/art_1/content?version=2",
    );
  });

  it("guesses a file's type from its name", () => {
    expect(mimeOfName("Clip.MOV")).toBe("video/quicktime");
    expect(mimeOfName("notes.md")).toBe("text/markdown");
    expect(mimeOfName("archive.unknown")).toBe("application/octet-stream");
  });
});
