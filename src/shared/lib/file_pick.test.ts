import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tauri: true,
  listener: undefined as undefined | ((event: { payload: unknown }) => void),
  unlisten: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (_name: string, listener: (event: { payload: unknown }) => void) => {
    host.listener = listener;
    return Promise.resolve(host.unlisten);
  },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: host.invoke }));

import {
  acceptList,
  listenForNativePicks,
  pickFile,
  pickFiles,
  pickPaths,
  useFilePickRequest,
} from "./file_pick";

const request = () => useFilePickRequest.getState().request!;

describe("asking the person to pick files", () => {
  beforeEach(() => {
    host.tauri = true;
    host.listener = undefined;
    host.unlisten.mockReset();
    host.invoke.mockReset();
    useFilePickRequest.setState({ request: null });
  });
  afterEach(() => useFilePickRequest.setState({ request: null }));

  it("reads the kinds a picker accepts, however they are written", () => {
    expect(acceptList(undefined)).toEqual([]);
    expect(acceptList("image/png, .JPG ,,")).toEqual(["image/png", ".jpg"]);
    expect(acceptList([" .PDF", ""])).toEqual([".pdf"]);
  });

  it("opens Misty's picker and answers with the files picked", async () => {
    const picking = pickFiles({ title: "Attach", multiple: true });
    expect(request()).toMatchObject({
      kind: "files",
      options: { title: "Attach", multiple: true },
    });
    const file = new File(["x"], "x.txt");
    request().answer([file] as never);
    await expect(picking).resolves.toEqual([file]);
    expect(useFilePickRequest.getState().request).toBeNull();
  });

  it("picks a single file, or nothing when the picker is closed", async () => {
    const one = pickFile({ title: "Choose a picture" });
    expect(request().options).toMatchObject({ multiple: false, title: "Choose a picture" });
    request().answer([] as never);
    await expect(one).resolves.toBeUndefined();
  });

  it("answers an earlier picker with nothing when another one opens", async () => {
    const first = pickFiles();
    const second = pickPaths({ folders: true, start: "/Users/ana" });
    await expect(first).resolves.toEqual([]);
    expect(request()).toMatchObject({ kind: "paths", options: { folders: true } });
    request().answer(["/Users/ana/Work"] as never);
    await expect(second).resolves.toEqual(["/Users/ana/Work"]);
  });

  it("shows a picker the native side asked for and sends the answer back", async () => {
    const stop = listenForNativePicks();
    host.listener!({
      payload: { id: 7, title: "Open", folders: false, multiple: true, accept: [".md"] },
    });
    expect(request()).toMatchObject({
      kind: "paths",
      options: { title: "Open", multiple: true, accept: [".md"] },
    });
    host.invoke.mockResolvedValueOnce(undefined);
    await request().answer(["/a.md"] as never);
    expect(host.invoke).toHaveBeenCalledWith("files_pick_answer", { id: 7, paths: ["/a.md"] });
    expect(useFilePickRequest.getState().request).toBeNull();
    stop();
    await Promise.resolve();
    await Promise.resolve();
    expect(host.unlisten).toHaveBeenCalled();
  });

  it("raises a failed answer only when something was picked", async () => {
    listenForNativePicks();
    host.listener!({ payload: { id: 1, title: "", folders: true, multiple: false, accept: [] } });
    const cancelled = request();
    host.invoke.mockRejectedValueOnce(new Error("gone"));
    await expect(cancelled.answer([] as never)).resolves.toBeUndefined();

    host.listener!({ payload: { id: 2, title: "", folders: true, multiple: false, accept: [] } });
    host.invoke.mockRejectedValueOnce(new Error("gone"));
    await expect(request().answer(["/x"] as never)).rejects.toThrow("gone");
  });

  it("listens for nothing outside the app", () => {
    host.tauri = false;
    const stop = listenForNativePicks();
    expect(host.listener).toBeUndefined();
    stop();
  });
});
