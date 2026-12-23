import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, Source, SourceStat } from "@/features/files";
import { answer, flush, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), ...ui }));

import { dropClip } from "./computer_clip";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import { createFileActions } from "./file_actions";
import { canDropIn } from "./file_drag";
import { computerItem, diskItem, landingOf, sourceItem, type FilesPlace } from "./model";
import { createBrowserStore } from "./store/browser_store";
import { useCut } from "./store/cut_store";
import type { TransferWhere } from "./transfers";
import { usePlacesStore } from "./use_files_places";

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
const stat = (path: string, more: Partial<SourceStat> = {}): SourceStat => ({
  path,
  name: path.split("/").pop() ?? path,
  folder: false,
  size: 1,
  modified: 1,
  ...more,
});
const inDrive = (path: string, more: Partial<SourceStat> = {}) =>
  sourceItem("drive", stat(path, more), true);
const inBucket = (path: string) => sourceItem("bucket", stat(path), true);
const here = (path: string) => diskItem(entry(path));
const place = (source: string, path: string) =>
  ({ kind: "source", source, name: source, path, writable: true }) as const;

const added = (id: string, service: string): Source => ({
  id,
  kind: "cloud_drive",
  name: `My ${id}`,
  origin: { type: "cloud", service, account: "", root: "", options: {} },
  contents: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});

function setup(at: FilesPlace) {
  const store = createBrowserStore(at);
  const api = {
    conflicts: vi.fn(async (): Promise<Record<string, string> | null> => ({})),
    trashReady: vi.fn(async () => true),
  };
  const run = vi.fn(
    async (_label: string, work: (opId: string) => Promise<unknown>, _where?: TransferWhere) =>
      work("op1"),
  );
  const actions = createFileActions({
    store,
    run: run as never,
    ask: () => api as unknown as FilesDialogs,
    changed: vi.fn(),
    next: () => undefined,
  });
  return { actions, api, run, selected: () => [...store.getState().selected] };
}
const errors = () =>
  ui.notify.mock.calls.map(([notice]) => (notice as { message: string }).message);
const transfers = () => sent("sources_transfer");

beforeEach(() => {
  resetNative();
  dropClip();
  ui.notify.mockClear();
  useCut.setState({ ids: new Set() });
  usePlacesStore.setState({
    sourcePlaces: {
      sources: [added("drive", "gdrive"), added("bucket", "s3"), added("box", "dropbox")],
      volumes: [],
    },
  });
  answer("sources_transfer", { created: [], failed: [], cancelled: false });
});

describe("where cloud files can go", () => {
  it("takes them in cloud folders and here, not on another computer", () => {
    const studio = { kind: "computer", device: "studio", name: "Studio", path: "/x" } as const;
    expect(canDropIn(place("drive", "b"), [inDrive("a/x")], false)).toBe(true);
    expect(canDropIn(place("bucket", ""), [inDrive("a/x")], false)).toBe(true);
    expect(canDropIn(place("bucket", ""), [here("/a/x")], false)).toBe(true);
    expect(canDropIn({ kind: "disk", path: "/a" }, [inDrive("a/x")], false)).toBe(true);
    expect(canDropIn(studio, [inDrive("a/x")], true)).toBe(false);
    expect(canDropIn(place("drive", ""), [computerItem("studio", entry("/x"))], true)).toBe(false);
  });

  it("doesn't move them to where they are, or a folder into itself", () => {
    const folder = inDrive("a/f", { folder: true });
    expect(canDropIn(place("drive", "a"), [inDrive("a/x")], false)).toBe(false);
    expect(canDropIn(place("drive", "a"), [inDrive("a/x")], true)).toBe(true);
    expect(canDropIn(place("drive", "a/f"), [folder], true)).toBe(false);
    expect(canDropIn(place("drive", "a/f/deep"), [folder], false)).toBe(false);
    expect(canDropIn(place("drive", "a/f2"), [folder], false)).toBe(true);
    expect(canDropIn(place("bucket", "a/f"), [folder], false)).toBe(true);
  });

  it("lands in folders that can be written, not in a list of photos", () => {
    expect(landingOf(place("drive", ""))).toEqual({ device: null, source: "drive", path: "" });
    expect(landingOf({ ...place("drive", ""), writable: false })).toBeUndefined();
    expect(landingOf({ ...place("drive", ""), photos: true })).toBeUndefined();
  });
});

describe("dropping", () => {
  it("moves within one place and copies to another, unless asked to move", async () => {
    const { actions } = setup(place("drive", "b"));
    await actions.drop([inDrive("a/x")], { source: "drive", path: "b" }, false);
    await actions.drop([inDrive("a/x")], { source: "bucket", path: "b" }, false);
    await actions.drop([inDrive("a/x")], { source: "bucket", path: "b" }, false, "move");
    await actions.drop([here("/a/x")], { source: "drive", path: "b" }, false, "move");
    await actions.drop([inDrive("a/x")], { dir: "/here" }, false, "move");
    expect(transfers()).toMatchObject([
      { op: "move", direction: { direction: "between", source: "drive", to: "drive" } },
      { op: "copy", direction: { direction: "between", source: "drive", to: "bucket" } },
      { op: "move", direction: { direction: "between", source: "drive", to: "bucket" } },
      { op: "move", direction: { direction: "upload", source: "drive", folder: "b" } },
      { op: "move", direction: { direction: "download", source: "drive", dir: "/here" } },
    ]);
  });

  it("leaves what is already there", async () => {
    const { actions } = setup(place("drive", "a"));
    await actions.drop([inDrive("a/x")], { source: "drive", path: "a" }, false);
    await actions.drop([inDrive("top")], { source: "drive", path: "" }, false);
    expect(transfers()).toEqual([]);
  });

  it("says what has to go through this computer", async () => {
    const { actions } = setup(place("drive", ""));
    await actions.drop([computerItem("studio", entry("/x"))], { source: "drive", path: "" }, true);
    expect(errors()[0]).toContain("Copy them to this computer first.");
    expect(transfers()).toEqual([]);
  });

  it("selects what landed in the open folder", async () => {
    const { actions, selected } = setup(place("bucket", "in"));
    answer("sources_transfer", { created: ["in/x"], failed: [], cancelled: false });
    await actions.drop([here("/a/x")], { source: "bucket", path: "in" }, true);
    expect(selected()).toEqual(["bucket:in/x"]);
  });
});

describe("a name that is taken", () => {
  it("asks, and passes each answer on by the item it is about", async () => {
    const { actions, api } = setup(place("drive", "b"));
    answer("sources_list_dir", [stat("b/x"), stat("b/other")]);
    api.conflicts.mockResolvedValueOnce({ "a/x": "keep-both" });
    await actions.drop([inDrive("a/x"), inDrive("a/y")], { source: "drive", path: "b" }, false);
    const [[asked, op, dir]] = api.conflicts.mock.calls as unknown as [
      [{ source: string; replaced: string }[], string, string],
    ];
    expect(asked).toMatchObject([
      { source: "a/x", replaced: "Replacing it moves it to the Google Drive trash." },
    ]);
    expect([op, dir]).toEqual(["move", "b"]);
    expect(transfers()).toEqual([
      {
        direction: {
          direction: "between",
          source: "drive",
          paths: ["a/x", "a/y"],
          to: "drive",
          folder: "b",
        },
        op: "move",
        resolutions: { "a/x": "keep-both" },
        opId: "op1",
      },
    ]);
  });

  it("never replaces on its own", async () => {
    const { actions, api } = setup(place("drive", "b"));
    answer("sources_list_dir", [stat("b/x")]);
    api.conflicts.mockResolvedValueOnce(null);
    await actions.drop([inDrive("a/x")], { source: "drive", path: "b" }, false);
    expect(transfers()).toEqual([]);
    answer("sources_list_dir", []);
    await actions.drop([inDrive("a/x")], { source: "drive", path: "b" }, false);
    expect(transfers()[0].resolutions).toEqual({});
  });

  it("stops when it can't tell which names are taken", async () => {
    const { actions } = setup(place("drive", "b"));
    refuse("sources_list_dir", "Google Drive can't be reached.");
    await actions.drop([inDrive("a/x")], { source: "drive", path: "b" }, false);
    expect(transfers()).toEqual([]);
    expect(errors()).toEqual(["Google Drive can't be reached."]);
  });

  it("tells names apart the way the place does", async () => {
    const { actions, api } = setup(place("box", ""));
    api.conflicts.mockResolvedValue({ "/a/x.TXT": "skip" });
    answer("sources_list_dir", [stat("X.txt")]);
    await actions.drop([here("/a/x.TXT")], { source: "bucket", path: "" }, true);
    expect(api.conflicts).not.toHaveBeenCalled();
    await actions.drop([here("/a/x.TXT")], { source: "box", path: "" }, true);
    expect(api.conflicts).toHaveBeenCalledTimes(1);
  });

  it("asks about names here too, and before anything goes to the Trash", async () => {
    const { actions, api } = setup({ kind: "disk", path: "/here" });
    answer("op:files.list", { path: "/here", entries: [entry("/here/x")] });
    api.conflicts.mockResolvedValue({ "a/x": "replace" });
    api.trashReady.mockResolvedValueOnce(false);
    await actions.drop([inDrive("a/x")], { dir: "/here" }, true);
    expect(transfers()).toEqual([]);
    await actions.drop([inDrive("a/x")], { dir: "/here" }, true);
    expect(transfers()[0]).toMatchObject({ op: "copy", resolutions: { "a/x": "replace" } });
  });

  it("asks about the Trash before a move takes files off this computer", async () => {
    const { actions, api } = setup(place("drive", ""));
    api.trashReady.mockResolvedValueOnce(false);
    await actions.drop([here("/a/x")], { source: "drive", path: "" }, false, "move");
    expect(transfers()).toEqual([]);
  });
});

describe("copy, cut, paste and duplicate", () => {
  it("pastes what was copied in one place into another", async () => {
    setup(place("drive", "a")).actions.clip([inDrive("a/x"), inDrive("a/y")], false);
    expect(sent("files_clipboard_set")).toEqual([]);
    await setup(place("bucket", "in")).actions.paste();
    expect(transfers()).toMatchObject([
      {
        op: "copy",
        direction: { source: "drive", paths: ["a/x", "a/y"], to: "bucket", folder: "in" },
      },
    ]);
  });

  it("moves what was cut once, and here as well", async () => {
    setup(place("drive", "a")).actions.clip([inDrive("a/x")], true);
    expect([...useCut.getState().ids]).toEqual(["drive:a/x"]);
    const { actions } = setup({ kind: "disk", path: "/here" });
    await actions.paste();
    await actions.paste();
    expect(transfers()).toMatchObject([
      { op: "move", direction: { direction: "download", paths: ["a/x"], dir: "/here" } },
    ]);
    expect(useCut.getState().ids.size).toBe(0);
  });

  it("carries items of several places together", async () => {
    setup({ kind: "tag", name: "Work", color: 0 }).actions.clip(
      [here("/a/l"), inDrive("a/x"), inBucket("b/y")],
      false,
    );
    await setup(place("drive", "in")).actions.paste();
    expect(transfers()).toMatchObject([
      { direction: { direction: "upload", source: "drive", paths: ["/a/l"] } },
      { direction: { direction: "between", source: "drive", paths: ["a/x"] } },
      { direction: { direction: "between", source: "bucket", paths: ["b/y"] } },
    ]);
  });

  it("pastes files of this computer, but not copied text", async () => {
    answer("files_clipboard", { paths: ["/a/x"], cut: false });
    const { actions } = setup(place("drive", ""));
    await actions.paste();
    expect(transfers()).toMatchObject([{ direction: { direction: "upload", paths: ["/a/x"] } }]);
    answer("files_clipboard", { paths: [], cut: false });
    await actions.paste();
    expect(errors()).toEqual(["Only copied files can be pasted in cloud storage."]);
    expect(sent("op:files.paste_new")).toEqual([]);
  });

  it("duplicates each one beside itself, without a question", async () => {
    const { actions, api } = setup(place("drive", "a"));
    answer("sources_list_dir", [stat("a/x"), stat("a/y")]);
    actions.duplicate([inDrive("a/x"), inDrive("a/y"), inDrive("b/z")]);
    await flush();
    await flush();
    expect(api.conflicts).not.toHaveBeenCalled();
    expect(transfers()).toMatchObject([
      { op: "copy", direction: { paths: ["a/x", "a/y"], to: "drive", folder: "a" } },
      { op: "copy", direction: { paths: ["b/z"], to: "drive", folder: "b" } },
    ]);
  });

  it("says what stayed behind", async () => {
    const { actions } = setup(place("drive", ""));
    answer("sources_transfer", {
      created: [],
      failed: [{ path: "a/x", error: "It changed while it was copied." }],
      cancelled: false,
    });
    await actions.drop([inDrive("a/x")], { source: "bucket", path: "" }, false, "move");
    expect(errors()).toEqual(["x couldn't be moved: It changed while it was copied."]);
  });
});
