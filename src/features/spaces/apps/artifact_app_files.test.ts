import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  api: {
    get: vi.fn(),
    create: vi.fn(),
    saveVersion: vi.fn(),
    content: vi.fn(),
  },
  load: vi.fn(),
  now: { artifacts: [] as unknown[] },
}));

vi.mock("@/features/spaces/api/artifacts", () => ({ artifactsAPI: mocks.api }));
vi.mock("@/features/spaces/artifacts/use_space_artifacts", () => ({
  loadSpaceArtifacts: mocks.load,
  spaceArtifactsNow: () => mocks.now,
}));

import { SpaceRequestError } from "@/features/spaces/api/api";
import {
  announceArtifact,
  announceArtifactDeleted,
} from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import {
  artifactFileRef,
  artifactHostError,
  createArtifactFileCalls,
  type AppFileChange,
} from "./artifact_app_files";
import { artifactEntry, artifactFileStore, liveTextName } from "./artifact_file_store";
import { HostError } from "./protocol";

const SPACE = "space-1";

function artifact(id: string, name: string, more: Partial<Artifact> = {}): Artifact {
  return {
    id,
    space_id: SPACE,
    name,
    mime: name.endsWith(".png") ? "image/png" : "text/plain",
    size: 10,
    current_version: 1,
    version_count: 1,
    agent_id: "",
    thread_id: "",
    project_id: "",
    path: "",
    created_by: "me",
    updated_by: "me",
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-02T00:00:00Z",
    ...more,
  };
}

function setup() {
  const host = { pickFiles: vi.fn(), saved: vi.fn(), openRoute: vi.fn() };
  const files = createArtifactFileCalls(SPACE, "sketch", host);
  return {
    host,
    files,
    call: (name: string, params: Record<string, unknown> = {}) => files.calls[name]!(params),
  };
}

beforeEach(() => {
  for (const fn of Object.values(mocks.api)) fn.mockReset();
  mocks.load.mockReset();
  mocks.load.mockResolvedValue(undefined);
  mocks.now.artifacts = [];
});

describe("artifactHostError", () => {
  it("turns the server's refusals into the app's codes", () => {
    expect(artifactHostError(new SpaceRequestError("too big", 413)).code).toBe("invalid");
    expect(artifactHostError(new SpaceRequestError("gone", 404)).code).toBe("not_found");
    expect(artifactHostError(new SpaceRequestError("odd", 418)).code).toBe("internal");
    expect(artifactHostError("plain words").message).toBe("plain words");
    expect(artifactHostError(42).message).toBe("Something went wrong with the Space's artifacts.");
    const kept = new HostError("conflict", "kept");
    expect(artifactHostError(kept)).toBe(kept);
  });

  it("gives a file a size of zero when the server's is unknown", () => {
    expect(artifactFileRef(artifact("a", "x.txt", { size: Number.NaN })).size).toBe(0);
  });
});

describe("files.list", () => {
  it("pages through the Space's artifacts of the kinds the app takes", async () => {
    mocks.now.artifacts = [
      artifact("a", "one.png"),
      artifact("b", "two.txt"),
      artifact("c", "three.png"),
      artifact("d", "four.png"),
    ];
    const { call } = setup();
    const first = (await call("files.list", { accept: ["image/*"], limit: 2 })) as {
      files: { id: string }[];
      next_cursor?: string;
    };
    expect(first.files.map((file) => file.id)).toEqual(["a", "c"]);
    expect(first.next_cursor).toBe("2");
    const second = (await call("files.list", {
      accept: ["image/*"],
      limit: 2,
      cursor: first.next_cursor,
    })) as { files: { id: string }[]; next_cursor?: string };
    expect(second.files.map((file) => file.id)).toEqual(["d"]);
    expect(second.next_cursor).toBeUndefined();
    expect(mocks.load).toHaveBeenCalledWith(SPACE);
  });

  it("says when the artifacts couldn't load", async () => {
    mocks.load.mockRejectedValue(new SpaceRequestError("no access", 403));
    const { call } = setup();
    await expect(call("files.list")).rejects.toMatchObject({ code: "permission_denied" });
  });
});

describe("uploading and saving", () => {
  it("uploads a new artifact and announces it", async () => {
    mocks.api.create.mockResolvedValue(artifact("new", "note.txt"));
    const heard = vi.fn();
    window.addEventListener("misty:space-artifact-event", heard);
    const { call } = setup();
    const file = await call("files.upload", {
      name: " note.txt ",
      data: new Blob(["hello"]),
      mime: "text/plain",
    });
    window.removeEventListener("misty:space-artifact-event", heard);
    expect(file).toMatchObject({ id: "new", name: "note.txt", version: 1 });
    const [space, name, bytes, options] = mocks.api.create.mock.calls[0]!;
    expect([space, name, options]).toEqual([SPACE, "note.txt", { mime: "text/plain" }]);
    expect(new TextDecoder().decode(bytes as Uint8Array)).toBe("hello");
    expect(heard).toHaveBeenCalledOnce();
  });

  it.each([
    [{ name: "", data: new Uint8Array([1]) }, "The file needs a name."],
    [{ name: "a/b.txt", data: new Uint8Array([1]) }, "A file's name can't hold a slash."],
    [{ name: "a.txt" }, "The file's bytes are missing."],
  ])("refuses an upload of %j", async (params, message) => {
    const { call } = setup();
    await expect(call("files.upload", params)).rejects.toEqual(new HostError("invalid", message));
  });

  it("saves a new file the first time, then new versions of it", async () => {
    mocks.api.create.mockResolvedValue(artifact("doc", "doc.txt"));
    mocks.api.saveVersion.mockResolvedValue(artifact("doc", "doc.txt", { current_version: 2 }));
    const { call, host } = setup();
    await call("files.save", { name: "doc.txt", data: new ArrayBuffer(3) });
    const saved = await call("files.save", { name: "doc.txt", data: new Uint8Array([1, 2]) });
    expect(saved).toMatchObject({ id: "doc", version: 2 });
    expect(mocks.api.saveVersion).toHaveBeenCalledWith(SPACE, "doc", expect.any(Uint8Array));
    expect(host.saved.mock.calls.map(([, how]) => how)).toEqual(["new", "version"]);
  });

  it("makes the file again when the one it saved over is gone", async () => {
    mocks.api.create
      .mockResolvedValueOnce(artifact("doc", "doc.txt"))
      .mockResolvedValueOnce(artifact("doc-2", "doc.txt"));
    mocks.api.saveVersion.mockRejectedValue(new SpaceRequestError("gone", 404));
    const { call, host } = setup();
    await call("files.save", { name: "doc.txt", data: new Uint8Array([1]) });
    await expect(
      call("files.save", { name: "doc.txt", data: new Uint8Array([2]) }),
    ).resolves.toMatchObject({ id: "doc-2" });
    expect(host.saved.mock.calls.map(([, how]) => how)).toEqual(["new", "new"]);
  });

  it("passes on other failures to save a version", async () => {
    mocks.api.create.mockResolvedValue(artifact("doc", "doc.txt"));
    mocks.api.saveVersion.mockRejectedValue(new SpaceRequestError("busy", 409));
    const { call } = setup();
    await call("files.save", { name: "doc.txt", data: new Uint8Array([1]) });
    await expect(
      call("files.save", { name: "doc.txt", data: new Uint8Array([2]) }),
    ).rejects.toMatchObject({ code: "conflict" });
  });
});

describe("picking, downloading and opening", () => {
  it("lets the person pick files and remembers the ones it knows", async () => {
    mocks.now.artifacts = [artifact("a", "pic.png")];
    mocks.api.saveVersion.mockResolvedValue(artifact("a", "pic.png", { current_version: 2 }));
    const { call, host } = setup();
    host.pickFiles.mockResolvedValue([artifactFileRef(artifact("a", "pic.png"))]);
    await call("files.pick", { accept: ["image/*", 3], multiple: true });
    expect(host.pickFiles).toHaveBeenCalledWith({ accept: ["image/*"], multiple: true });
    await call("files.save", { name: "pic.png", data: new Uint8Array([1]) });
    expect(mocks.api.saveVersion).toHaveBeenCalledWith(SPACE, "a", expect.any(Uint8Array));
  });

  it("downloads a version of a file's bytes", async () => {
    mocks.api.get.mockResolvedValue(artifact("a", "pic.png"));
    mocks.api.content.mockResolvedValue(new Blob(["png"]));
    const { call } = setup();
    const result = (await call("files.download", { file_id: "a", version: 2 })) as {
      file: { id: string };
      data: ArrayBuffer;
    };
    expect(result.file.id).toBe("a");
    expect(new TextDecoder().decode(result.data)).toBe("png");
    expect(mocks.api.content).toHaveBeenCalledWith(SPACE, "a", 2);
    await call("files.download", { file_id: "a", version: -1 });
    expect(mocks.api.content).toHaveBeenLastCalledWith(SPACE, "a", undefined);
  });

  it("says a file is gone or missing", async () => {
    mocks.api.get.mockRejectedValue(new SpaceRequestError("gone", 404));
    const { call } = setup();
    await expect(call("files.download", { file_id: "a" })).rejects.toEqual(
      new HostError("not_found", "That file isn't in the Space's artifacts any more."),
    );
    await expect(call("files.download", {})).rejects.toMatchObject({ code: "invalid" });
    mocks.api.get.mockRejectedValue(new SpaceRequestError("no", 403));
    await expect(call("files.open", { file_id: "a" })).rejects.toMatchObject({
      code: "permission_denied",
    });
  });

  it("opens a file in another app through the window", async () => {
    mocks.api.get.mockResolvedValue(artifact("a", "pic.png"));
    const { call, host } = setup();
    await call("files.open", { file_id: "a", app_id: "viewer" });
    expect(host.openRoute).toHaveBeenCalledWith(expect.stringMatching(/viewer\?file=a$/));
    await call("files.open", { file_id: "a", app_id: "sketch" });
    expect(host.openRoute).toHaveBeenCalledOnce();
  });
});

describe("watching files", () => {
  it("tells the app what was added, changed and removed", async () => {
    mocks.now.artifacts = [artifact("a", "old.png")];
    const { files } = setup();
    const seen: AppFileChange[] = [];
    const stop = files.watch({ accept: ["image/*"] }, (change) => seen.push(change));
    await Promise.resolve();
    announceArtifact(artifact("a", "old.png", { current_version: 2 }));
    announceArtifact(artifact("b", "new.png"));
    announceArtifact(artifact("c", "skip.txt"));
    announceArtifact(artifact("z", "other.png", { space_id: "space-2" }));
    announceArtifactDeleted(SPACE, "b");
    announceArtifactDeleted(SPACE, "never-seen");
    stop();
    announceArtifact(artifact("d", "late.png"));
    expect(
      seen.map((change) => [change.kind, "file" in change ? change.file.id : change.id]),
    ).toEqual([
      ["changed", "a"],
      ["added", "b"],
      ["removed", "b"],
    ]);
  });
});

describe("artifact file store", () => {
  it("names live text files by their extension", () => {
    expect(liveTextName({ name: "README.MD" })).not.toBeNull();
    expect(liveTextName({ name: "photo.png" })).toBeNull();
    expect(liveTextName({ name: "Makefile" })).toBeNull();
  });

  it("describes an artifact as a file entry", () => {
    expect(artifactEntry(artifact("a", "a.txt", { updated_at: "not a date" }))).toMatchObject({
      id: "a",
      path: "/a.txt",
      mtime_ms: 0,
      version: 1,
    });
  });

  it("reads, writes and copies artifacts", async () => {
    const store = artifactFileStore(SPACE);
    mocks.api.get.mockResolvedValue(artifact("a", "a.png"));
    const entry = (await store.entry("a"))!;
    expect(entry.name).toBe("a.png");
    mocks.api.content.mockResolvedValue(new Blob(["abc"]));
    expect(new TextDecoder().decode(await store.read(entry))).toBe("abc");
    mocks.api.saveVersion.mockResolvedValue(artifact("a", "a.png", { current_version: 3 }));
    expect((await store.write(entry, new Uint8Array([1]), 1)).version).toBe(3);
    mocks.api.create.mockResolvedValue(artifact("b", "copy.png"));
    await store.copy(entry, "copy.png", new Uint8Array([1]));
    expect(mocks.api.create).toHaveBeenCalledWith(SPACE, "copy.png", expect.anything(), {
      mime: "image/png",
    });
    await expect(store.versions!("a")).resolves.toEqual({ version: 3, content_version: 3 });
    expect(store.ref!(entry)).toMatchObject({ id: "a", mime: "image/png" });
  });

  it("finds nothing for a missing artifact and passes on other failures", async () => {
    const store = artifactFileStore(SPACE);
    mocks.api.get.mockRejectedValueOnce(new SpaceRequestError("gone", 404));
    await expect(store.entry("x")).resolves.toBeNull();
    mocks.api.get.mockRejectedValueOnce(new SpaceRequestError("no", 403));
    await expect(store.entry("x")).rejects.toMatchObject({ code: "permission_denied" });
    mocks.api.get.mockResolvedValueOnce(artifact("x", "x.txt", { current_version: 5 }));
    await expect(store.versions!("x")).resolves.toEqual({ version: 5, content_version: 5 });
  });

  it("describes an entry it hasn't seen from the entry itself", () => {
    const store = artifactFileStore(SPACE);
    expect(
      store.ref!({
        id: "q",
        path: "/q.bin",
        name: "q.bin",
        kind: "file",
        size: 4,
        mtime_ms: 0,
        state: "downloaded",
        version: 2,
        content_version: 2,
      }),
    ).toEqual({
      id: "q",
      name: "q.bin",
      mime: "application/octet-stream",
      size: 4,
      version: 2,
      updated_at: new Date(0).toISOString(),
    });
  });

  it("follows changes to the Space's artifacts", () => {
    const store = artifactFileStore(SPACE);
    const listener = vi.fn();
    const stop = store.watch(listener);
    announceArtifact(artifact("a", "a.txt"));
    announceArtifact(artifact("b", "b.txt", { space_id: "space-2" }));
    announceArtifactDeleted(SPACE, "a");
    stop();
    expect(listener.mock.calls).toEqual([
      [{ items: [expect.objectContaining({ id: "a" })] }],
      [{ items: [], removed: ["a"] }],
    ]);
  });
});
