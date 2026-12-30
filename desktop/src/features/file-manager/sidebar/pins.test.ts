import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, Source, SourcePlaces } from "@/features/file-access";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));

import { diskItem, sourceItem } from "@/features/file-manager/model";
import { movePin, pinFolders, pinnable, pinOf, stepPin, useGonePins, usePins } from "./pins";

const local = (id: string, path: string, volume?: string): Source => ({
  id,
  kind: "folder",
  name: id,
  origin: { type: "local", path, volume },
  contents: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});
const cloud: Source = {
  ...local("cloud", "/"),
  kind: "cloud_drive",
  origin: { type: "cloud", service: "gdrive", account: "", root: "", options: {} },
};
const places: SourcePlaces = {
  sources: [local("a", "/a"), cloud, local("b", "/b"), local("c", "/c")],
  volumes: [],
};
const item = (path: string, kind: FileEntry["kind"] = "folder") =>
  diskItem({
    name: path.slice(1),
    path,
    kind,
    size: 0,
    modifiedMs: 0,
    createdMs: 0,
    hidden: false,
  });

beforeEach(() => {
  resetNative();
  localStorage.clear();
});

describe("pins", () => {
  it("keep the order the person gives them, with new ones at the end", () => {
    const { result, rerender } = renderHook((now: SourcePlaces) => usePins(now), {
      initialProps: places,
    });
    const names = () => result.current.map((pin) => pin.name);
    expect(names()).toEqual(["a", "b", "c"]);
    act(() => movePin(result.current, "c", "a", false));
    expect(names()).toEqual(["c", "a", "b"]);
    act(() => stepPin(result.current, "c", 1));
    expect(names()).toEqual(["a", "c", "b"]);
    act(() => stepPin(result.current, "a", -1));
    expect(names()).toEqual(["a", "c", "b"]);
    rerender({ ...places, sources: [local("new", "/new"), ...places.sources] });
    expect(names()).toEqual(["a", "c", "b", "new"]);
  });

  it("takes only folders on this computer that aren't pinned yet", () => {
    expect(pinOf("/a", places)?.id).toBe("a");
    expect(pinOf("/", places)).toBeUndefined();
    expect(pinnable([item("/a"), item("/x")], places)).toEqual(["/x"]);
    expect(pinnable([item("/x"), item("/x.txt", "file")], places)).toEqual([]);
    const there = sourceItem(
      "cloud",
      {
        path: "x",
        name: "x",
        folder: true,
        size: 0,
        modified: 0,
      },
      true,
    );
    expect(pinnable([there], places)).toEqual([]);
    expect(pinnable([], places)).toEqual([]);
  });

  it("pins the folders that can be, when one of them can't", async () => {
    answer("sources_add_folder", ({ path }: Record<string, unknown>) => {
      if (path === "/no") throw new Error("Misty can't open this folder.");
      return local("x", String(path));
    });
    await pinFolders(["/no", "/yes"]);
    expect(sent("sources_add_folder")).toEqual([
      { path: "/no", contents: false },
      { path: "/yes", contents: false },
    ]);
  });

  it("tells a folder that is gone from one whose drive isn't connected", async () => {
    const pins: SourcePlaces = {
      sources: [local("gone", "/gone", "disk"), local("away", "/Volumes/USB/x", "usb")],
      volumes: [
        {
          fingerprint: "disk",
          name: "Macintosh HD",
          mount: "/",
          from: "",
          fsType: "apfs",
          kind: "primary",
          total: 1,
          free: 1,
          readOnly: false,
        },
      ],
    };
    refuse("op:files.info", "x: It isn't there anymore.");
    const { result, rerender } = renderHook(
      ({ at }: { at: number }) => useGonePins(usePins(pins), pins.volumes, at),
      { initialProps: { at: 1 } },
    );
    await waitFor(() =>
      expect(result.current).toEqual({ gone: "Not found", away: "Not connected" }),
    );
    answer("op:files.info", {});
    rerender({ at: 2 });
    await waitFor(() => expect(result.current).toEqual({}));
  });

  it("doesn't call a folder gone when it only couldn't be read", async () => {
    refuse("op:files.info", "Misty can't open this folder.");
    const { result } = renderHook(() => useGonePins(usePins(places), places.volumes, 1));
    await waitFor(() => expect(sent("op:files.info")).toHaveLength(3));
    await act(async () => undefined);
    expect(result.current).toEqual({});
  });
});
