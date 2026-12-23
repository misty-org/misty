import { describe, expect, it, vi } from "vitest";
import type { FilesProblem, PhoneFile } from "@/places/source";
import type { Folders } from "../../../../modules/folders";
import { folderSource } from "@/places/phone/folder_source";

const file = (path: string, folder = false): PhoneFile => ({ path, name: path.split("/").pop()!, folder, size: 10, modifiedAt: 5 });

function phone(more: Partial<Folders> = {}) {
  const listeners = new Set<(now: { job: string; part: number }) => void>();
  const did: string[] = [];
  const say = (what: string) => async (_id: string, path: string, into: unknown) => void did.push([what, path, into].filter(Boolean).join(" "));
  const native = {
    move: say("move"),
    copy: say("copy"),
    moveOver: say("moveOver"),
    copyOver: say("copyOver"),
    remove: say("remove"),
    stop: vi.fn(),
    addListener: (_: string, told: (now: { job: string; part: number }) => void) => {
      listeners.add(told);
      return { remove: () => listeners.delete(told) };
    },
    ...more,
  } as unknown as Folders;
  return { source: folderSource(native, "misty", "Misty"), native, did, listeners, tell: (job: string, part: number) => listeners.forEach((told) => told({ job, part })) };
}

describe("a folder on this phone", () => {
  it("turns a code into a sentence that names the file or the folder", async () => {
    const failing = (code: string) => phone({ list: () => Promise.reject(Object.assign(new Error("native words"), { code })) }).source.list("/Trips");
    await expect(failing("gone")).rejects.toMatchObject({ code: "gone", message: "“Trips” isn't there any more. It may have been moved or deleted." });
    await expect(failing("folder")).rejects.toMatchObject({ code: "folder", message: expect.stringContaining("can't open “Misty” any more") });
    await expect(failing("ERR_SOMETHING")).rejects.toMatchObject({ code: "failed", message: expect.not.stringContaining("native words") });
  });

  it("moves nothing when one folder would go into itself", async () => {
    const { source, did } = phone();
    await expect(source.put!([file("/a.txt"), file("/Trips", true)], "/Trips/2026", "move")).rejects.toMatchObject({ code: "into_itself" });
    await expect(source.put!([file("/Trips", true)], "/Trips", "copy")).rejects.toMatchObject({ code: "into_itself" });
    expect(did).toEqual([]);
    await source.put!([file("/Trips", true)], "/Trips 2", "move");
    expect(did).toEqual(["move /Trips /Trips 2"]);
  });

  it("leaves what is already there when moving, and copies it when copying", async () => {
    const { source, did } = phone();
    await source.put!([file("/a.txt"), file("/In/b.txt")], "/", "move");
    await source.put!([file("/a.txt")], "/", "copy");
    expect(did).toEqual(["move /In/b.txt /", "copy /a.txt /"]);
  });

  it("goes on with what is left after a problem, and says how many are done", async () => {
    let full = true;
    const did: string[] = [];
    const { source } = phone({
      copy: async (_id, path) => {
        if (path === "/b.txt" && full) throw Object.assign(new Error(""), { code: "full" });
        did.push(path);
      },
    });
    const told = vi.fn();
    const problem = await source.put!([file("/a.txt"), file("/b.txt"), file("/c.txt")], "/In", "copy", told).catch((error: unknown) => error as FilesProblem);
    expect(problem).toMatchObject({ code: "full" });
    expect(told.mock.calls).toEqual([[0, 3], [1, 3]]);
    full = false;
    await problem!.rest!();
    expect(did).toEqual(["/a.txt", "/b.txt", "/c.txt"]);
  });

  it("says which names are taken, and never asks about a file that is there already", async () => {
    const there = [file("/In/A.txt"), file("/In/b.txt"), file("/In/Cafe\u0301.txt")];
    const { source } = phone({ list: async () => there as never });
    const here = await source.taken!([file("/a.txt"), file("/In/b.txt"), file("/c.txt"), file("/Caf\u00e9.txt")], "/In", true);
    expect([...here].map(([path, old]) => [path, old.path])).toEqual([["/a.txt", "/In/A.txt"], ["/Caf\u00e9.txt", "/In/Cafe\u0301.txt"]]);
    // What comes from elsewhere is asked about by the name it would get.
    expect([...(await source.taken!([{ path: "ph://1", name: ".b.txt", folder: false, size: 0 }], "/In", false)).keys()]).toEqual(["ph://1"]);
  });

  it("replaces only what it was told to", async () => {
    const { source, did } = phone();
    const over = new Map([["/a.txt", file("/In/a.txt")]]);
    await source.put!([file("/a.txt"), file("/b.txt")], "/In", "copy", undefined, undefined, over);
    await source.put!([file("/a.txt"), file("/b.txt")], "/In", "move", undefined, undefined, over);
    expect(did).toEqual(["copyOver /a.txt /In/a.txt", "copy /b.txt /In", "moveOver /a.txt /In/a.txt", "move /b.txt /In"]);
  });

  it("leaves what changed since the person was asked, and keeps both when it tries again", async () => {
    const { source, did } = phone({ copyOver: () => Promise.reject(Object.assign(new Error(""), { code: "changed" })) });
    const over = new Map([["/a.txt", file("/In/a.txt")]]);
    const problem = await source.put!([file("/a.txt")], "/In", "copy", undefined, undefined, over).catch((error: unknown) => error as FilesProblem);
    expect(problem).toMatchObject({ code: "newer", message: "“a.txt” changed after you were asked, so it wasn't replaced. Try again to keep both." });
    await problem!.rest!();
    expect(did).toEqual(["copy /a.txt /In"]);
  });

  it("stops before the next file", async () => {
    const stop = new AbortController();
    const did: string[] = [];
    const { source } = phone({ move: async (_id, path) => void (did.push(path), stop.abort()) });
    await expect(source.put!([file("/a.txt"), file("/b.txt")], "/In", "move", undefined, stop.signal)).rejects.toMatchObject({ code: "stopped" });
    expect(did).toEqual(["/a.txt"]);
  });

  it("duplicates a file into the folder it is in", async () => {
    const { source, did } = phone();
    await source.duplicate!([file("/Trips/a.txt")]);
    expect(did).toEqual(["copy /Trips/a.txt /Trips"]);
  });

  it("refuses names that can't be kept, before the phone sees them", async () => {
    const createFolder = vi.fn();
    const { source } = phone({ createFolder });
    for (const name of ["", "  ", "a/b", ".hidden"]) await expect(source.createFolder!("/", name)).rejects.toMatchObject({ code: "name" });
    expect(createFolder).not.toHaveBeenCalled();
  });

  it("tells only its own progress, in bytes, and stops listening", async () => {
    let finish = (_: { uri: string; size: number; modifiedAt: number }) => {};
    let job = "";
    const { source, tell, listeners } = phone({
      bring: (_id, _path, given) => {
        job = given;
        return new Promise((resolve) => (finish = resolve));
      },
    });
    const told = vi.fn();
    const contents = source.contents(file("/a.txt"), told);
    tell("another", 0.9);
    tell(job, 0.5);
    finish({ uri: "file:///a.txt", size: 12, modifiedAt: 6 });
    await expect(contents).resolves.toEqual({ uri: "file:///a.txt", file: { ...file("/a.txt"), size: 12, modifiedAt: 6 } });
    expect(told.mock.calls).toEqual([[5, 10]]);
    expect(listeners.size).toBe(0);
  });

  it("ends a move only with what the phone says was copied", async () => {
    let kept = 0;
    const removeCopied = vi.fn(async () => kept);
    const { source, did } = phone({ lies: async () => "", removeCopied });
    const { source: other } = phone();
    const leave = await source.setOut!(file("/Trip", true), other, "/", "move");
    const copied = [file("/Trip", true), file("/Trip/a.txt")];
    await expect(leave!(copied, "/Trip")).resolves.toBeUndefined();
    expect(removeCopied).toHaveBeenCalledWith("misty", "/Trip", copied.map(({ path, folder, size, modifiedAt }) => ({ path, folder, size, modifiedAt })), "misty", "/Trip");
    kept = 2;
    await expect(leave!(copied, "/Trip")).resolves.toBe("2 things in it weren't copied");
    expect(did).toEqual([]);
  });

  it("refuses a move into the item itself, also through another added folder", async () => {
    const { source: other } = phone();
    const { source } = phone({ lies: async () => "inside" });
    await expect(source.setOut!(file("/Trip", true), other, "/", "move")).rejects.toMatchObject({ code: "into_itself" });
    const { source: beside } = phone({ lies: async () => "beside" });
    await expect(beside.setOut!(file("/Trip", true), other, "/", "move")).rejects.toMatchObject({ code: "beside" });
    await expect(beside.setOut!(file("/Trip", true), other, "/", "copy")).resolves.toBeTypeOf("function");
  });

  it("stops at once while a file is being fetched", async () => {
    const { source, native } = phone({ bring: () => new Promise(() => {}) });
    const stop = new AbortController();
    const contents = source.contents(file("/a.txt"), undefined, stop.signal);
    stop.abort();
    await expect(contents).rejects.toMatchObject({ code: "stopped" });
    expect(native.stop).toHaveBeenCalledOnce();
  });

  it("waits for the phone's own answer when adding is stopped", async () => {
    const added = { ...file("/a.txt"), readOnly: false };
    let finish = (_: typeof added) => {};
    const { source } = phone({ add: () => new Promise((resolve) => (finish = resolve)) });
    const stop = new AbortController();
    const adding = source.add!("file:///x", "a.txt", "/", undefined, stop.signal);
    stop.abort();
    finish(added);
    await expect(adding).resolves.toEqual(added);
  });

  it("finds names in every folder, passing over one that can't be opened", async () => {
    const tree: Record<string, PhoneFile[]> = {
      "/": [file("/Trips", true), file("/Closed", true), file("/trip plan.txt")],
      "/Trips": [file("/Trips/Plan for the trip.txt"), file("/Trips/Cafe\u0301 plan.txt")],
    };
    const { source } = phone({ list: async (_id, path) => (tree[path] ?? Promise.reject(new Error("closed"))) as never });
    expect((await source.find!("trip PLAN")).map(({ path }) => path)).toEqual(["/trip plan.txt", "/Trips/Plan for the trip.txt"]);
    expect((await source.find!("café")).map(({ path }) => path)).toEqual(["/Trips/Cafe\u0301 plan.txt"]);
    expect(await source.find!(" ")).toEqual([]);
  });

  it("draws a small picture once, and again after a change", async () => {
    const thumbnail = vi.fn(async () => "file:///small.png");
    const { source } = phone({ thumbnail });
    await source.thumbnail!(file("/a.png"), 200);
    await source.thumbnail!(file("/a.png"), 200);
    await source.thumbnail!({ ...file("/a.png"), modifiedAt: 6 }, 200);
    expect(thumbnail).toHaveBeenCalledTimes(2);
    expect(await source.thumbnail!(file("/Trips", true), 200)).toBeUndefined();
  });
});
