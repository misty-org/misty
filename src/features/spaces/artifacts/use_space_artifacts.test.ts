import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: { list: vi.fn(), content: vi.fn(), create: vi.fn(), get: vi.fn(), open: vi.fn() },
}));
vi.mock("@/features/files", () => ({ readFileFromPath: vi.fn() }));
vi.mock("@/features/spaces/api/attachments", () => ({
  spaceAttachmentsAPI: { attachmentContent: vi.fn() },
}));

import { readFileFromPath } from "@/features/files";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { artifactGateway } from "./artifact_gateway";
import {
  announceArtifact,
  announceArtifactDeleted,
  dispatchArtifactEvent,
  onArtifactChange,
  type ArtifactChange,
} from "./artifact_events";
import type { Artifact } from "./artifact_types";
import { useArtifactContent, useArtifactThumbs } from "./use_artifact_content";
import {
  loadSpaceArtifacts,
  resetSpaceArtifacts,
  spaceArtifactsNow,
  useSpaceArtifacts,
} from "./use_space_artifacts";

const api = vi.mocked(artifactsAPI);

function artifact(id: string, more: Partial<Artifact> = {}): Artifact {
  return {
    id,
    space_id: "s1",
    name: `${id}.png`,
    mime: "image/png",
    size: 10,
    current_version: 1,
    version_count: 1,
    agent_id: "",
    thread_id: "",
    project_id: "",
    path: "",
    created_by: "u1",
    updated_by: "u1",
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
    ...more,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  resetSpaceArtifacts();
  URL.createObjectURL = vi.fn((blob: Blob) => `blob:${(blob as Blob).size}`);
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => {
  cleanup();
  resetSpaceArtifacts();
});

describe("artifact events", () => {
  it("hands listeners a change or a delete, and ignores anything else", () => {
    const seen: ArtifactChange[] = [];
    const stop = onArtifactChange((change) => seen.push(change));
    const made = artifact("a1");
    announceArtifact(made);
    announceArtifactDeleted("s1", "a1");
    dispatchArtifactEvent({
      id: 1,
      space_id: "s1",
      type: "artifact.changed",
      payload: {},
      created_at: "",
    });
    dispatchArtifactEvent({
      id: 2,
      space_id: "s1",
      type: "artifact.deleted",
      payload: { id: "" },
      created_at: "",
    });
    dispatchArtifactEvent({ id: 3, space_id: "s1", type: "other", payload: {}, created_at: "" });
    stop();
    announceArtifact(made);
    expect(seen).toEqual([
      { kind: "changed", spaceId: "s1", artifact: made },
      { kind: "deleted", spaceId: "s1", id: "a1" },
    ]);
  });
});

describe("artifact events", () => {
  it("reads the server's artifact through Misty's native side before anyone hears of it", async () => {
    const made = artifact("a2");
    api.open.mockResolvedValue(made);
    const seen: ArtifactChange[] = [];
    const stop = onArtifactChange((change) => seen.push(change));
    const wire = { id: "a2", project_id: "p1", name: "plan.md", mime: "text/markdown", path: "" };
    dispatchArtifactEvent({
      id: 4,
      space_id: "s1",
      type: "artifact.changed",
      payload: { artifact: wire, project_id: "p1" },
      created_at: "",
    });
    await waitFor(() => expect(seen).toEqual([{ kind: "changed", spaceId: "s1", artifact: made }]));
    expect(api.open).toHaveBeenCalledWith(wire);
    api.open.mockRejectedValueOnce(new Error("not ours"));
    dispatchArtifactEvent({
      id: 5,
      space_id: "s1",
      type: "artifact.changed",
      payload: { artifact: wire },
      created_at: "",
    });
    await Promise.resolve();
    stop();
    expect(seen).toHaveLength(1);
  });
});

describe("a Space's artifacts", () => {
  it("loads them newest first, once, and follows changes and deletes for that Space only", async () => {
    api.list.mockResolvedValue([
      artifact("old", { updated_at: "2026-11-01T00:00:00Z" }),
      artifact("new", { updated_at: "2026-11-03T00:00:00Z" }),
    ]);
    const { result } = renderHook(() => useSpaceArtifacts("s1"));
    expect(result.current.loaded).toBe(false);
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.artifacts.map((each) => each.id)).toEqual(["new", "old"]);

    await loadSpaceArtifacts("s1");
    expect(api.list).toHaveBeenCalledTimes(1);

    act(() => announceArtifact(artifact("old", { updated_at: "2026-11-05T00:00:00Z" })));
    expect(result.current.artifacts.map((each) => each.id)).toEqual(["old", "new"]);

    act(() => announceArtifact(artifact("elsewhere", { space_id: "s2" })));
    expect(result.current.artifacts).toHaveLength(2);

    act(() => announceArtifactDeleted("s1", "new"));
    expect(result.current.artifacts.map((each) => each.id)).toEqual(["old"]);
  });

  it("says why a load failed, and loads again on retry", async () => {
    api.list.mockRejectedValueOnce(new Error("Server down"));
    const { result } = renderHook(() => useSpaceArtifacts("s1"));
    await waitFor(() => expect(result.current.error).toBe("Server down"));
    expect(result.current.loaded).toBe(false);

    api.list.mockResolvedValueOnce([artifact("a1")]);
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.error).toBe("");
    expect(spaceArtifactsNow("s1").artifacts.map((each) => each.id)).toEqual(["a1"]);
  });

  it("falls back to a plain failure when the error says nothing", async () => {
    api.list.mockRejectedValueOnce("nope");
    await loadSpaceArtifacts("s3");
    expect(spaceArtifactsNow("s3").error).toBe("The artifacts couldn't load.");
  });

  it("shares one load between callers and reloads when forced", async () => {
    api.list.mockResolvedValue([]);
    const first = loadSpaceArtifacts("s1");
    const second = loadSpaceArtifacts("s1");
    expect(second).toBe(first);
    await first;
    await loadSpaceArtifacts("s1", true);
    expect(api.list).toHaveBeenCalledTimes(2);
    expect(spaceArtifactsNow("unknown")).toEqual({ artifacts: [], loaded: false, error: "" });
  });
});

describe("artifact content", () => {
  it("reads a text artifact as text and frees its address when it goes", async () => {
    api.content.mockResolvedValue(new Blob(["hello"], { type: "text/plain" }));
    const { result, unmount } = renderHook(() => useArtifactContent("s1", "a1", 2, true));
    expect(result.current.state).toBe("loading");
    await waitFor(() => expect(result.current.state).toBe("ready"));
    expect(api.content).toHaveBeenCalledWith("s1", "a1", 2);
    expect(result.current).toMatchObject({ url: "blob:5", text: "hello" });
    unmount();
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:5");
  });

  it("leaves the text out when not asked for it", async () => {
    api.content.mockResolvedValue(new Blob(["abc"]));
    const { result } = renderHook(() => useArtifactContent("s1", "a1", 1, false));
    await waitFor(() => expect(result.current.state).toBe("ready"));
    expect(result.current).toMatchObject({ text: undefined });
  });

  it("says why it failed and tries again on retry", async () => {
    api.content.mockRejectedValueOnce(new Error("Gone"));
    const { result } = renderHook(() => useArtifactContent("s1", "a1", 1, false));
    await waitFor(() => expect(result.current).toMatchObject({ state: "failed", error: "Gone" }));
    api.content.mockRejectedValueOnce(undefined);
    act(() => result.current.retry());
    await waitFor(() =>
      expect(result.current).toMatchObject({
        state: "failed",
        error: "The preview couldn't load.",
      }),
    );
    expect(api.content).toHaveBeenCalledTimes(2);
  });

  it("makes covers only for files small enough to draw, once per version", async () => {
    api.content.mockResolvedValue(new Blob(["x"]));
    const list = [
      artifact("pic"),
      artifact("doc", { mime: "application/pdf" }),
      artifact("huge", { size: 20_000_000 }),
    ];
    const { result, rerender } = renderHook(({ items }) => useArtifactThumbs(items), {
      initialProps: { items: list },
    });
    await waitFor(() => expect(result.current).toEqual({ pic: "blob:1" }));
    rerender({ items: [...list] });
    expect(api.content).toHaveBeenCalledTimes(2);
    expect(api.content).toHaveBeenCalledWith("s1", "pic", 1);
    expect(api.content).toHaveBeenCalledWith("s1", "doc", 1);
    expect(api.content).not.toHaveBeenCalledWith("s1", "huge", 1);
  });

  it("drops the previous cover immediately when a new version is requested", async () => {
    api.content
      .mockResolvedValueOnce(new Blob(["old"]))
      .mockRejectedValueOnce(new Error("Unavailable"));
    const { result, rerender } = renderHook(
      (version: number) => useArtifactThumbs([artifact("revised", { current_version: version })]),
      { initialProps: 1 },
    );
    await waitFor(() => expect(result.current.revised).toBe("blob:3"));
    rerender(2);
    expect(result.current.revised).toBeUndefined();
    await waitFor(() => expect(api.content).toHaveBeenCalledWith("s1", "revised", 2));
    expect(result.current.revised).toBeUndefined();
  });

  it("tries a failed thumbnail again next time", async () => {
    api.content.mockRejectedValueOnce(new Error("no"));
    const one = [artifact("retry", { current_version: 7 })];
    const first = renderHook(() => useArtifactThumbs(one));
    await waitFor(() => expect(api.content).toHaveBeenCalledTimes(1));
    first.unmount();
    api.content.mockResolvedValueOnce(new Blob(["yy"]));
    const second = renderHook(() => useArtifactThumbs(one));
    await waitFor(() => expect(second.result.current).toEqual({ retry: "blob:2" }));
  });
});

describe("artifactGateway", () => {
  it("saves bytes as an artifact and tells the Space", async () => {
    const made = artifact("made");
    api.create.mockResolvedValue(made);
    const seen: ArtifactChange[] = [];
    const stop = onArtifactChange((change) => seen.push(change));
    await expect(
      artifactGateway.saveArtifact("s1", "made.png", new Uint8Array([1]), { agent_id: "ag" }),
    ).resolves.toBe(made);
    stop();
    expect(api.create).toHaveBeenCalledWith("s1", "made.png", new Uint8Array([1]), {
      agent_id: "ag",
    });
    expect(seen).toEqual([{ kind: "changed", spaceId: "s1", artifact: made }]);
  });

  it("saves a file from disk under its own name unless given one", async () => {
    const file = new File(["x"], "disk.txt");
    vi.mocked(readFileFromPath).mockResolvedValue(file);
    api.create.mockResolvedValue(artifact("f"));
    await artifactGateway.saveFileAsArtifact("s1", "/tmp/disk.txt", "  ");
    expect(api.create).toHaveBeenLastCalledWith("s1", "disk.txt", file, {});
    await artifactGateway.saveFileAsArtifact("s1", "/tmp/disk.txt", " Named ");
    expect(api.create).toHaveBeenLastCalledWith("s1", "Named", file, {});
  });

  it("gives back an artifact as a file with its name and type", async () => {
    api.get.mockResolvedValue(artifact("a1", { name: "photo.png", mime: "image/png" }));
    api.content.mockResolvedValue(new Blob(["png"], { type: "application/octet-stream" }));
    const file = await artifactGateway.artifactFile("s1", "a1");
    expect(file.name).toBe("photo.png");
    expect(file.type).toBe("image/png");
    expect(await file.text()).toBe("png");
  });
});
