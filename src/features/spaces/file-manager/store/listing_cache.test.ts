import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/files";
import {
  answer,
  emit,
  flush,
  refuse,
  resetNative,
  sent,
} from "@/features/spaces/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/spaces/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/spaces/file-manager/tests/native")).webview,
);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/agents", () => import("@/features/spaces/file-manager/tests/agents"));

import type { FilesPlace } from "@/features/spaces/file-manager/model";
import {
  cachedListing,
  listingKey,
  refreshListing,
  refreshUnwatched,
  retainListing,
  useListing,
  useListingStore,
  useListings,
} from "./listing_cache";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 1,
  modifiedMs: 1,
  createdMs: 0,
  hidden: false,
  ...more,
});
const ids = (place: FilesPlace, hidden = false) =>
  cachedListing(place, hidden)?.map((item) => item.id) ?? null;
const entryAt = (place: FilesPlace, hidden = false) =>
  useListingStore.getState().entries[listingKey(place, hidden)];

let seq = 0;
const folder = () => {
  seq += 1;
  return { kind: "disk", path: `/f${seq}` } as const;
};

beforeEach(() => resetNative());

describe("watched folders", () => {
  it("opens a watch, follows its changes and closes it when let go", async () => {
    const place = folder();
    answer("files_watch_open", (args: Record<string, unknown>) => ({
      id: `w-${args.path}`,
      path: args.path,
      entries: [entry(`${place.path}/a`), entry(`${place.path}/.h`, { hidden: true })],
    }));
    const release = retainListing(place, false);
    expect(entryAt(place).status).toBe("loading");
    await waitFor(() => expect(ids(place)).toEqual([`${place.path}/a`]));
    const watch = `w-${place.path}`;
    emit("files://folder", {
      id: watch,
      added: [entry(`${place.path}/b`), entry(`${place.path}/.x`, { hidden: true })],
      changed: [entry(`${place.path}/a`, { size: 50 }), entry(`${place.path}/c`)],
      removed: [],
    });
    expect(ids(place)).toEqual([`${place.path}/a`, `${place.path}/b`, `${place.path}/c`]);
    expect(cachedListing(place, false)?.[0].size).toBe(50);
    emit("files://folder", { id: watch, added: [], changed: [], removed: [`${place.path}/b`] });
    expect(ids(place)).toEqual([`${place.path}/a`, `${place.path}/c`]);
    emit("files://folder", { id: "someone-else", added: [], changed: [], removed: [] });
    release();
    release();
    await flush();
    expect(sent("files_watch_close")).toEqual([{ id: watch }]);
    expect(ids(place)).toEqual([`${place.path}/a`, `${place.path}/c`]);
  });

  it("reads the folder again when a watch resets", async () => {
    const place = folder();
    answer("files_watch_open", { id: "reset-w", path: place.path, entries: [] });
    answer("op:files.list", { path: place.path, entries: [entry(`${place.path}/z`)] });
    const release = retainListing(place, false);
    await waitFor(() => expect(ids(place)).toEqual([]));
    emit("files://folder", { id: "reset-w", added: [], changed: [], removed: [], reset: true });
    await waitFor(() => expect(ids(place)).toEqual([`${place.path}/z`]));
    release();
  });

  it("replays changes that came while the watch was opening", async () => {
    const place = folder();
    let open: (watch: unknown) => void = () => undefined;
    answer("files_watch_open", () => new Promise((resolve) => (open = resolve)));
    const release = retainListing(place, false);
    await flush();
    emit("files://folder", {
      id: "early-w",
      added: [entry(`${place.path}/late`)],
      changed: [],
      removed: [],
    });
    open({ id: "early-w", path: place.path, entries: [entry(`${place.path}/first`)] });
    await waitFor(() => expect(ids(place)).toEqual([`${place.path}/first`, `${place.path}/late`]));
    release();
  });

  it("falls back to reading the folder when it can't be watched", async () => {
    const place = folder();
    refuse("files_watch_open", "watch failed");
    answer("op:files.list", { path: place.path, entries: [entry(`${place.path}/only`)] });
    const release = retainListing(place, false);
    await waitFor(() => expect(ids(place)).toEqual([`${place.path}/only`]));
    release();
  });

  it("closes a watch that opens after the folder was let go", async () => {
    const place = folder();
    let open: (watch: unknown) => void = () => undefined;
    answer("files_watch_open", () => new Promise((resolve) => (open = resolve)));
    const release = retainListing(place, false);
    await flush();
    release();
    open({ id: "gone-w", path: place.path, entries: [] });
    await waitFor(() => expect(sent("files_watch_close")).toContainEqual({ id: "gone-w" }));
    expect(ids(place)).toBeNull();
  });
});

describe("read places", () => {
  it("reads a place, says when it fails, and keeps shown items on a later failure", async () => {
    const place: FilesPlace = { kind: "tag", name: `T${++seq}`, color: 1 };
    refuse("op:files.tagged", "index offline");
    const release = retainListing(place, false);
    await waitFor(() => expect(entryAt(place).status).toBe("failed"));
    expect(entryAt(place).error).toBe("index offline");
    answer("op:files.tagged", [entry("/x")]);
    answer("sources_tagged", []);
    refreshListing(listingKey(place, false));
    await waitFor(() => expect(ids(place)).toEqual(["/x"]));
    expect(entryAt(place).error).toBeUndefined();
    refuse("op:files.tagged", "again");
    refreshUnwatched();
    await waitFor(() => expect(entryAt(place).error).toBe("again"));
    expect(entryAt(place).status).toBe("ready");
    expect(ids(place)).toEqual(["/x"]);
    release();
    refreshListing(listingKey(place, false));
  });

  it("drops a slower answer once a newer read has landed", async () => {
    const place: FilesPlace = { kind: "starred" };
    const replies: ((value: unknown) => void)[] = [];
    answer("op:files.starred", () => new Promise((resolve) => replies.push(resolve)));
    const release = retainListing(place, false);
    await flush();
    refreshListing(listingKey(place, false));
    await flush();
    replies[1]([entry("/new")]);
    await waitFor(() => expect(ids(place)).toEqual(["/new"]));
    replies[0]([entry("/old")]);
    await flush();
    expect(ids(place)).toEqual(["/new"]);
    release();
  });
});

describe("hooks", () => {
  it("useListing holds the place while mounted and retries on request", async () => {
    const place: FilesPlace = { kind: "recent" };
    answer("op:files.recent", [entry("/r1")]);
    const { result, unmount } = renderHook(() => useListing(place, true));
    await waitFor(() => expect(result.current.items?.map((item) => item.id)).toEqual(["/r1"]));
    answer("op:files.recent", [entry("/r2")]);
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.items?.map((item) => item.id)).toEqual(["/r2"]));
    unmount();
    const none = renderHook(() => useListing(undefined, false));
    expect(none.result.current.status).toBe("loading");
  });

  it("useListings holds several places at once", async () => {
    answer("op:files.collection", (input: Record<string, unknown>) => [entry(`/${input.kind}`)]);
    const { result, unmount } = renderHook(() =>
      useListings([{ kind: "screenshots" }, { kind: "videos" }], false),
    );
    await waitFor(() =>
      expect(result.current.map((each) => each.items?.[0]?.id)).toEqual([
        "/screenshots",
        "/videos",
      ]),
    );
    unmount();
  });

  it("forgets the oldest idle listings past eighty", async () => {
    answer("op:files.tagged", []);
    answer("sources_tagged", []);
    for (let index = 0; index < 90; index += 1) {
      const release = retainListing({ kind: "tag", name: `many${index}`, color: 0 }, false);
      await flush();
      release();
    }
    expect(Object.keys(useListingStore.getState().entries).length).toBeLessThanOrEqual(80);
  });
});
