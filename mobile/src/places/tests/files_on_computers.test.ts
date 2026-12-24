import { File } from "expo-file-system";
import { beforeEach, expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));
vi.mock("@/library/contents", async () => {
  const { Directory, File: Kept, Paths } = await import("./phone_files");
  let count = 0;
  return {
    contentsOf: async (_file: unknown, { source }: { source: string }) => source,
    keptFile: (name: string) => {
      const folder = new Directory(Paths.cache, "fixtures");
      folder.create();
      return new Kept(folder, `${++count}-${name}`);
    },
  };
});
// The search looks in the places it is given here, so the phone's own aren't needed.
vi.mock("../phone", () => ({ mistyFolder: () => undefined, pickedKnown: () => false }));
vi.mock("../file_places", () => ({ useFilePlaces: () => ({ places: [] }) }));

import type { Carrier } from "@misty/work/files/remote_transfers";
import { findClashes, settled, type Answer } from "../clashes";
import { computerSource, type ComputerSource } from "../computer_source";
import { startCopy } from "../copies";
import { useCopies } from "../copy_list";
import { makeFileKeeper, type Told } from "../file_keeper";
import { removeAsked, removeFiles } from "../removing";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile } from "../source";
import { findInPlaces, isReady, type PlaceFound } from "../use_files_found";
import { installMockHostTransport, mockCarrier, mockComputers } from "./computer_fixture";

installMockHostTransport();

// The fixtures take their time so it can be watched. Nobody watches here.
const later = globalThis.setTimeout;
vi.stubGlobal("setTimeout", (act: () => void, ms = 0) => later(act, ms / 20));
vi.setConfig({ testTimeout: 20_000 });

const made = new Map<string, ComputerSource>();
const open = (id: string) => {
  if (!made.has(id)) made.set(id, computerSource(mockComputers.find((item) => item.id === id)!, mockCarrier));
  const source = made.get(id)!;
  const place: FilePlace = { id: `computer:${id}`, kind: "computer", name: source.computer.name, root: "", computerId: id };
  return { place, source };
};
const text = (uri: string) => new File(uri).text();
const named = (files: PhoneFile[], name: string) => files.find((file) => file.name === name)!;
const draft = async (words: string) => {
  const file = new File((await import("../phone_cache")).unsavedFile("draft.md").uri);
  await file.write(words);
  return file.uri;
};
const ended = () => vi.waitFor(() => {
  const copy = useCopies.getState().copies.at(-1);
  if (!copy || copy.state === "running" || copy.state === "waiting") throw new Error("still going");
  return copy;
}, { timeout: 15_000, interval: 50 });

beforeEach(() => useCopies.setState({ copies: [] }));

test("a computer opens at its home folder", async () => {
  const { source } = open("mbp");
  const names = (await source.list("")).map((file) => file.name);
  expect(names).toContain("Documents");
  expect(await source.list("/Users/you/Documents/Empty folder")).toHaveLength(0);
  expect(await source.list("/Users/you/Pictures/Site photos")).toHaveLength(2000);
  await expect(source.list("/Users/you/Private")).rejects.toThrow("macOS keeps this folder closed to Misty.");
});

test.each([
  ["tower", "Linux tower is asleep or offline."],
  ["office", "Open Misty on Office iMac."],
  ["living", "Files is off on Living room Mac. Turn it on in its Settings, under Files."],
  ["old", "Remote control is off on Old MacBook. Turn it on in its Settings."],
  ["laptop", "Work laptop doesn't let this device open its files. You can change that in its Settings, under Files."],
  ["desk", "Turn on two-factor authentication to reach your other computers' files."],
  ["shop", "Shop computer didn't answer."],
])("%s says why it can't be opened", async (id, message) => {
  await expect(open(id).source.list("")).rejects.toEqual(new FilesProblem(expect.any(String) as never, message));
});

test("a computer that is asked opens once someone there says yes", async () => {
  const { source } = open("studio");
  for (let ask = 0; ask < 3; ask++) await expect(source.list("")).rejects.toMatchObject({ code: "device_waiting" });
  expect((await source.list("")).length).toBeGreaterThan(0);
});

test("a saved file has the new contents, and saving again works", async () => {
  const { source } = open("mbp");
  const file = named(await source.list("/Users/you/Projects/storefront"), "README.md");
  expect(await text((await source.contents(file)).uri)).toContain("# Storefront");
  const saved = await source.save!(file, await draft("one"));
  const again = await source.save!(saved, await draft("two"));
  expect(await text((await source.contents(again)).uri)).toBe("two");
  expect((await source.list("/Users/you/Projects/storefront")).filter((item) => item.name.startsWith("README"))).toHaveLength(1);
});

test("a file that changed meanwhile is never saved over", async () => {
  const { source } = open("mbp");
  const file = named(await source.list("/Users/you/Documents"), "Meeting notes.md");
  await source.contents(file);
  await new Promise((resolve) => setTimeout(resolve, 6000));
  await expect(source.save!(file, await draft("mine"))).rejects.toMatchObject({ code: "changed" });
  const now = named(await source.list("/Users/you/Documents"), "Meeting notes.md");
  expect(await text((await source.contents(now)).uri)).toContain("# Monday");
});

test("a folder moves to another computer, and only then leaves the first", async () => {
  const from = open("mbp");
  const to = open("mini");
  const folder = named(await from.source.list("/Users/you/Projects"), "storefront");
  startCopy(from, [folder], to, "/Users/you/Documents", "Documents", "move");
  expect(await ended()).toMatchObject({ state: "done", label: "Moved “storefront” to Documents" });
  expect((await to.source.list("/Users/you/Documents/storefront")).map((file) => file.name)).toEqual(expect.arrayContaining(["src", "package.json"]));
  expect(await from.source.list("/Users/you/Projects")).toHaveLength(0);
});

/** A folder on the phone that only takes files, and refuses the second one once. */
function phonePlace(refuse: boolean) {
  const added: { name: string; into: string; words: string }[] = [];
  let refused = !refuse;
  const place: FilePlace = { id: "misty", kind: "misty", name: "Misty", root: "/" };
  return {
    added,
    at: {
      place,
      source: {
        list: async () => [],
        contents: async (file: PhoneFile) => ({ uri: "", file }),
        createFolder: async (into: string, name: string) => ({ path: `${into === "/" ? "" : into}/${name}`, name, folder: true, size: 0, modifiedAt: 0 }),
        add: async (uri: string, name: string, into: string) => {
          if (added.length === 1 && !refused) {
            refused = true;
            throw new FilesProblem("full", "There isn't enough room.");
          }
          added.push({ name, into, words: await text(uri) });
          return { path: `${into}/${name}`, name, folder: false, size: 1, modifiedAt: 1 };
        },
      },
    },
  };
}

test("a folder comes to the phone with what is in it", async () => {
  const from = open("mini");
  const { source } = from;
  const { added, at } = phonePlace(false);
  await source.createFolder!("/Users/you/Documents", "Plans");
  await source.add!(await draft("a plan"), "Plan.md", "/Users/you/Documents/Plans");
  startCopy(from, [named(await source.list("/Users/you/Documents"), "Plans")], at, "/", "Misty", "copy");
  expect(await ended()).toMatchObject({ state: "done" });
  expect(added).toEqual([{ name: "Plan.md", into: "/Plans", words: "a plan" }]);
});

test("trying again goes on with what is left, and a move keeps what didn't arrive", async () => {
  const from = open("mini");
  const { source } = from;
  const { added, at } = phonePlace(true);
  for (const name of ["one.md", "two.md"]) await source.add!(await draft(name), name, "/Users/you/Backups");
  const files = (await source.list("/Users/you/Backups")).filter((file) => file.name.endsWith(".md"));
  startCopy(from, files, at, "/", "Misty", "move");
  const failed = await ended();
  expect(failed).toMatchObject({ state: "failed", problem: "There isn't enough room." });
  expect((await source.list("/Users/you/Backups")).filter((file) => file.name.endsWith(".md")).map((file) => file.name)).toEqual(["two.md"]);
  failed.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect(added.map((file) => file.name)).toEqual(["one.md", "two.md"]);
  expect((await source.list("/Users/you/Backups")).filter((file) => file.name.endsWith(".md"))).toHaveLength(0);
});

const inHome = (name: string) => `/Users/you/${name}`;

test("trying again inside a computer copies only what didn't land", async () => {
  const at = open("mbp");
  const { source } = at;
  const into = (await source.createFolder!(inHome("Desktop"), "Copies")).path;
  const files = (await source.list(inHome("Downloads"))).filter((file) => ["Fonts.zip", "order-20391.json"].includes(file.name));
  startCopy(at, files, at, into, "Copies", "copy");
  const failed = await ended();
  expect(failed).toMatchObject({ state: "failed", problem: "“Fonts.zip” is open in another app there. Close it, then try again." });
  expect((await source.list(into)).map((file) => file.name)).toEqual(["order-20391.json"]);
  failed.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect((await source.list(into)).map((file) => file.name).sort()).toEqual(["Fonts.zip", "order-20391.json"]);
});

test("nothing offers to copy again when nobody can tell what landed", async () => {
  const { place, source } = open("mini");
  const put = vi.fn(() => Promise.reject(new FilesProblem("timeout", "Mac mini didn't answer.", null)));
  const at = { place, source: { ...source, put } };
  startCopy(at, [{ path: "/a", name: "a", folder: false, size: 1, modifiedAt: 1 }], at, "/b", "b", "copy");
  const failed = await ended();
  expect(failed).toMatchObject({ state: "failed" });
  expect(failed.again).toBeUndefined();
});

test("a file whose original couldn't be taken away isn't copied again", async () => {
  const { added, at: to } = phonePlace(false);
  const from = open("mini");
  const file = named(await from.source.list(inHome("Documents")), "Ridge walk.docx");
  let refused = false;
  const source: FileSource = {
    ...from.source,
    setOut: async (...asked) => {
      const leaves = await from.source.setOut!(...asked);
      return async (...copied) => {
        if (refused) return leaves!(...copied);
        refused = true;
        throw new FilesProblem("asleep", "Mac mini is asleep or offline.");
      };
    },
  };
  startCopy({ place: from.place, source }, [file], to, "/", "Misty", "move");
  (await ended()).again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect(added).toHaveLength(1);
  expect((await from.source.list(inHome("Documents"))).map((item) => item.name)).not.toContain("Ridge walk.docx");
});

test("a move leaves the original that somebody saved during the copy", async () => {
  const [from, away] = [open("mini"), open("mbp")];
  const [folder, into] = [inHome("Backups"), inHome("Documents")];
  await from.source.add!(await draft("older words"), "Saved.md", folder);
  const file = named(await from.source.list(folder), "Saved.md");
  const save = async () => {
    const now = named(await from.source.list(folder), "Saved.md");
    await from.source.save!(now, await draft("newer words, more of them"));
  };
  for (const to of [away, phonePlace(false).at]) {
    const source: FileSource = {
      ...from.source,
      setOut: async (...asked) => {
        const leaves = await from.source.setOut!(...asked);
        return async (...copied) => (await save(), leaves!(...copied));
      },
    };
    // Between two computers, this phone only asks both ends.
    startCopy({ place: from.place, source }, [file], to, to === away ? into : "/", "there", "move");
    expect(await ended()).toMatchObject({ state: "done", note: "The original stayed on Mac mini because it changed while it was copied." });
    expect((await from.source.list(folder)).map((item) => item.name)).toContain("Saved.md");
  }
});

test("some that can't go to the Trash don't hide those that went", async () => {
  const at = open("mini");
  await at.source.add!(await draft("gone"), "Goes.md", inHome("Backups"));
  const file = named(await at.source.list(inHome("Backups")), "Goes.md");
  const missing = { ...file, name: "Missing.md", path: `${inHome("Backups")}/Missing.md` };
  await expect(removeFiles(at, [file, missing])).rejects.toBeInstanceOf(FilesProblem);
  const row = useCopies.getState().copies.at(-1)!;
  expect(row).toMatchObject({ label: "Moved “Goes.md” to the Trash", again: { label: "Put back" } });
  row.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect((await at.source.list(inHome("Backups"))).map((item) => item.name)).toContain("Goes.md");
});

test("what went to the Trash from here can be put back", async () => {
  const at = open("mini");
  await at.source.add!(await draft("keep me"), "Keep.md", inHome("Backups"));
  const file = named(await at.source.list(inHome("Backups")), "Keep.md");
  expect(await removeFiles(at, [file])).toBe(true);
  expect((await at.source.list(inHome("Backups"))).map((item) => item.name)).not.toContain("Keep.md");
  const row = useCopies.getState().copies.at(-1)!;
  expect(row).toMatchObject({ label: "Moved “Keep.md” to the Trash", again: { label: "Put back" } });
  row.again!.act();
  expect(await ended()).toMatchObject({ state: "done", label: "Put back “Keep.md”" });
  expect((await at.source.list(inHome("Backups"))).map((item) => item.name)).toContain("Keep.md");
});

test("a copy beside a file gets a name of its own", async () => {
  const { source } = open("mbp");
  const file = named(await source.list(inHome("Documents")), "Meeting notes.md");
  await source.duplicate!([file]);
  await source.duplicate!([file]);
  const names = (await source.list(inHome("Documents"))).map((item) => item.name);
  expect(names).toEqual(expect.arrayContaining(["Meeting notes.md", "Meeting notes copy.md", "Meeting notes copy 2.md"]));
});

test("hidden files are listed only when they are asked for, and a long list says that it is cut", async () => {
  const { source } = open("mbp");
  const names = async (hidden?: boolean) => (await source.list("", undefined, { hidden })).map((file) => file.name);
  expect(await names()).not.toContain(".zshrc");
  expect(await names(true)).toContain(".zshrc");
  const receipts = await source.list(inHome("Documents/Receipts"));
  expect(receipts).toHaveLength(400);
  expect(receipts.cut).toBe(true);
});

/** Photos with one picture, whose size nobody knows. */
const photosPlace = (remove: () => Promise<void>) => {
  const place: FilePlace = { id: "photos", kind: "photos", name: "Photos", root: "/" };
  const photo: PhoneFile = { path: "ph://1", name: "IMG_1.HEIC", folder: false, size: 0, modifiedAt: 1 };
  const source: FileSource = { list: async () => [photo], contents: async (file) => ({ uri: await draft("a picture"), file }), phoneAsks: true, remove };
  return { photo, at: { place, source } };
};

test("a move takes away only what was copied, and says what stayed", async () => {
  const { at: to } = phonePlace(false);
  const place: FilePlace = { id: "picked:1", kind: "picked", name: "Docs", root: "/" };
  const trip: PhoneFile = { path: "/Trip", name: "Trip", folder: true, size: 0, modifiedAt: 1 };
  const day: PhoneFile = { path: "/Trip/day.md", name: "day.md", folder: false, size: 3, modifiedAt: 1 };
  const remove = vi.fn();
  const ends: [readonly PhoneFile[], string][] = [];
  let why: string | undefined;
  const source: FileSource = {
    list: async () => [day, { ...day, path: "/Trip/.env", name: ".env", hidden: true }],
    // It was saved again after it was listed.
    contents: async (file) => ({ uri: await draft("day"), file: { ...file, size: 5, modifiedAt: 2 } }),
    remove,
    setOut: async () => async (copied, landed) => (ends.push([copied, landed]), why),
  };
  why = "1 thing in it wasn't copied";
  startCopy({ place, source }, [trip], to, "/", "Misty", "move");
  expect(await ended()).toMatchObject({ state: "done", label: "Copied “Trip” to Misty", note: "The original stayed in Docs because 1 thing in it wasn't copied." });
  expect(ends).toEqual([[[trip, { ...day, size: 5, modifiedAt: 2 }], "/Trip"]]);
  expect(remove).not.toHaveBeenCalled();
});

test("a no to iOS after a move leaves a copy, and is no problem", async () => {
  const { added, at: to } = phonePlace(false);
  const remove = vi.fn(() => Promise.reject(new FilesProblem("stopped", "Nothing was deleted.")));
  const { photo, at } = photosPlace(remove);
  startCopy(at, [photo], to, "/", "Misty", "move");
  expect(await ended()).toMatchObject({ state: "done", label: "Copied “IMG_1.HEIC” to Misty" });
  expect(added).toHaveLength(1);
  expect(remove).toHaveBeenCalledOnce();
});

test("deleting a photo says nothing after a no, and says so when Photos couldn't", async () => {
  const gone = vi.fn();
  const said = photosPlace(() => Promise.reject(new FilesProblem("stopped", "Nothing was deleted.")));
  await removeAsked(said.at, [said.photo], gone);
  expect(useCopies.getState().copies).toHaveLength(0);
  const broken = photosPlace(() => Promise.reject(new FilesProblem("failed", "Photos couldn't delete this. Try again.")));
  await removeAsked(broken.at, [broken.photo], gone);
  expect(useCopies.getState().copies).toMatchObject([{ state: "failed", label: "Couldn't delete “IMG_1.HEIC”" }]);
  expect(gone).not.toHaveBeenCalled();
});

test("parts have to come in order, counted from 0", async () => {
  const moved = () => undefined;
  const part = { from: "/nowhere", at: 0, size: 1 };
  const transfer = await mockCarrier.start({ to: "mini" });
  await expect(mockCarrier.send({ transfer, part: 1, ...part }, moved)).rejects.toMatchObject({ code: "wrong_part" });
  await mockCarrier.send({ transfer, part: 0, ...part }, moved);
  // The last one can be asked for again, after a lost connection.
  await mockCarrier.send({ transfer, part: 0, ...part }, moved);
  await mockCarrier.send({ transfer, part: 1, ...part }, moved);
});

test.each(["start", "send"] as const)("a file that changes after the check, at the carrier's %s, isn't replaced, and the person is asked", async (step) => {
  const { place, source: other } = open("mini");
  const name = `Shared at ${step}.md`;
  const mine = `Shared at ${step} (my changes).md`;
  const file = await other.add!(await draft("first"), name, inHome("Backups"));
  let changes = 0;
  /** Someone else saves the file, once, after this phone has looked at it. */
  const meanwhile = async (now: typeof step) => {
    if (now === step && !changes++) await other.save!(file, await draft("theirs"));
  };
  const carrier: Carrier = {
    ...mockCarrier,
    // The computer is asked to take the file after this, so it refuses at once.
    start: async (ends) => {
      await meanwhile("start");
      return mockCarrier.start(ends);
    },
    // The computer has said yes by now, so it finds out as the file lands.
    send: async (part, moved) => {
      await meanwhile("send");
      return mockCarrier.send(part, moved);
    },
  };
  const problems: Parameters<Told["onProblem"]>[0][] = [];
  const keeper = makeFileKeeper(
    { place, source: computerSource(other.computer, carrier), file, folder: inHome("Backups") },
    () => ({ onSaved: () => undefined, onProblem: (problem) => problems.push(problem) }),
    () => false,
  );
  keeper.changed(async (uri) => {
    await new File(uri).write("mine, and longer");
    return 16;
  });
  await keeper.flush();
  expect(changes).toBe(1);
  expect(problems).toEqual([{ message: `“${name}” changed on Mac mini while you were editing it.`, changed: true }]);
  const before = await other.list(inHome("Backups"));
  expect(await text((await other.contents(named(before, name))).uri)).toBe("theirs");
  expect(named(before, mine)).toBeUndefined();

  await keeper.both();
  const after = await other.list(inHome("Backups"));
  expect(await text((await other.contents(named(after, name))).uri)).toBe("theirs");
  expect(await text((await other.contents(named(after, mine))).uri)).toBe("mine, and longer");
});

test("a file that someone changes right after a save isn't replaced by the next one", async () => {
  const { source: other } = open("mini");
  const name = "Shared after a save.md";
  const file = await other.add!(await draft("first"), name, inHome("Backups"));
  let changes = 0;
  const carrier: Carrier = {
    ...mockCarrier,
    send: async (part, moved) => {
      await mockCarrier.send(part, moved);
      if (changes++) return;
      // This phone's version has landed. Someone else opens and saves it before this phone asks how it is there.
      const landed = named(await other.list(inHome("Backups")), name)!;
      await other.contents(landed);
      await other.save!(landed, await draft("theirs, after yours"));
    },
  };
  const source = computerSource(other.computer, carrier);
  const saved = await source.save!(file, await draft("mine"));
  await expect(source.save!(saved, await draft("mine again"))).rejects.toMatchObject({ code: "changed" });
  expect(changes).toBe(1);
  const now = await other.list(inHome("Backups"));
  expect(await text((await other.contents(named(now, name))).uri)).toBe("theirs, after yours");
});

test("a name that is taken is asked about, and Replace sends the old one to the Trash there", async () => {
  const at = open("mini");
  const { source } = at;
  const into = (await source.createFolder!(inHome("Backups"), "Asked")).path;
  const from = (await source.createFolder!(inHome("Backups"), "New")).path;
  for (const name of ["one.md", "two.md", "three.md", "four.md"]) {
    await source.add!(await draft(`new ${name}`), name, from);
    if (name !== "four.md") await source.add!(await draft(`old ${name}`), name, into);
  }
  const files = await source.list(from);
  const clashes = await findClashes(files, at, into, true);
  expect(clashes.map(({ item, replaces }) => [item.name, replaces])).toEqual([["one.md", true], ["two.md", true], ["three.md", true]]);
  const answers = new Map<string, Answer>([["one.md", "replace"], ["two.md", "both"], ["three.md", "skip"]].map(([name, answer]) => [`${from}/${name}`, answer as Answer]));
  const goes = settled(files, clashes, answers);
  startCopy(at, goes.files, at, into, "Asked", "move", goes.over);
  expect(await ended()).toMatchObject({ state: "done" });
  const words = await Promise.all((await source.list(into)).map(async (file) => [file.name, await text((await source.contents(file)).uri)]));
  expect(Object.fromEntries(words)).toEqual({ "one.md": "new one.md", "two.md": "old two.md", "two 2.md": "new two.md", "three.md": "old three.md", "four.md": "new four.md" });
  // What was skipped stays where it was, also in a move.
  expect((await source.list(from)).map((file) => file.name)).toEqual(["three.md"]);
});

test("a file from another computer replaces only what was chosen", async () => {
  const [from, to] = [open("mbp"), open("mini")];
  const file = await from.source.add!(await draft("theirs"), "Read me.md", inHome("Desktop"));
  await to.source.add!(await draft("old"), file.name, inHome("Backups"));
  const [clash] = await findClashes([file], to, inHome("Backups"), false);
  expect(clash).toMatchObject({ there: { name: file.name }, replaces: true });
  startCopy(from, [file], to, inHome("Backups"), "Backups", "copy", new Map([[file.path, clash!.there]]));
  expect(await ended()).toMatchObject({ state: "done" });
  expect((await to.source.list(inHome("Backups"))).filter((item) => item.name.startsWith("Read me"))).toHaveLength(1);
});

test("a folder that comes through the phone isn't called whole before it is", async () => {
  const { source, place } = open("mini");
  const names = async () => (await source.list(inHome("Backups"))).map((file) => file.name).filter((name) => name.startsWith("Hike"));
  const hike: PhoneFile = { path: "/Hike", name: "Hike", folder: true, size: 0, modifiedAt: 1 };
  const map: PhoneFile = { path: "/Hike/map.md", name: "map.md", folder: false, size: 3, modifiedAt: 1 };
  let broken = true;
  const phone: FileSource = {
    list: async () => [map],
    contents: async (file) => {
      if (broken) throw new FilesProblem("offline", "It couldn't be fetched.");
      return { uri: await draft("map"), file };
    },
  };
  startCopy({ place: { id: "misty", kind: "misty", name: "Misty", root: "/" }, source: phone }, [hike], { place, source }, inHome("Backups"), "Backups", "copy");
  const failed = await ended();
  expect(await names()).toEqual(["Hike (not finished)"]);
  broken = false;
  failed.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect(await names()).toEqual(["Hike"]);
});

test("a file that changed after the question isn't replaced, and trying again keeps both", async () => {
  const { source, place } = open("mini");
  const old = await source.add!(await draft("old"), "plan.md", inHome("Backups"));
  await source.save!(old, await draft("newer words"));
  const phone: FileSource = { list: async () => [], contents: async (file) => ({ uri: await draft("mine"), file }) };
  const mine: PhoneFile = { path: "/plan.md", name: "plan.md", folder: false, size: 4, modifiedAt: 1 };
  startCopy({ place: { id: "misty", kind: "misty", name: "Misty", root: "/" }, source: phone }, [mine], { place, source }, inHome("Backups"), "Backups", "copy", new Map([["/plan.md", old]]));
  const failed = await ended();
  expect(failed).toMatchObject({ state: "failed" });
  expect(failed.problem).toContain("Try again to keep both");
  failed.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect((await source.list(inHome("Backups"))).filter((file) => file.name.startsWith("plan"))).toHaveLength(2);
});

test("a folder that comes through the phone takes the old one's name once all of it is there", async () => {
  const { source, place } = open("mini");
  await source.createFolder!(inHome("Backups"), "Trip");
  await source.add!(await draft("old"), "old.md", inHome("Backups/Trip"));
  const old = named(await source.list(inHome("Backups")), "Trip");
  const trip: PhoneFile = { path: "/Trip", name: "Trip", folder: true, size: 0, modifiedAt: 1 };
  const day: PhoneFile = { path: "/Trip/day.md", name: "day.md", folder: false, size: 3, modifiedAt: 1 };
  let broken = true;
  const phone: FileSource = {
    list: async () => [day],
    contents: async (file) => {
      if (broken) throw new FilesProblem("offline", "It couldn't be fetched.");
      return { uri: await draft("day"), file };
    },
  };
  startCopy({ place: { id: "misty", kind: "misty", name: "Misty", root: "/" }, source: phone }, [trip], { place, source }, inHome("Backups"), "Backups", "copy", new Map([["/Trip", old]]));
  const failed = await ended();
  expect(failed).toMatchObject({ state: "failed" });
  expect((await source.list(inHome("Backups/Trip"))).map((file) => file.name)).toEqual(["old.md"]);
  broken = false;
  failed.again!.act();
  expect(await ended()).toMatchObject({ state: "done" });
  expect((await source.list(inHome("Backups/Trip"))).map((file) => file.name)).toEqual(["day.md"]);
  expect((await source.list(inHome("Backups"))).filter((file) => file.name.startsWith("Trip"))).toHaveLength(1);
});

test("tags come along from a computer", async () => {
  const { source } = open("mbp");
  expect(named(await source.list(inHome("Desktop")), "Winter launch plan.docx").tags).toEqual([{ name: "Important", color: 6 }, { name: "Shop", color: 4 }]);
});

test("search asks only computers that are open, and waits for none of them", async () => {
  const [mbp, tower] = [open("mbp"), open("tower")];
  await mbp.source.list("");
  await tower.source.list("").catch(() => undefined);
  expect([isReady(mbp.source), isReady(tower.source), isReady(open("office").source)]).toEqual([true, false, false]);
  const silent: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }), find: () => new Promise(() => undefined) };
  const slow: FilePlace = { id: "picked:1", kind: "picked", name: "Slow drive", root: "/" };
  const told: PlaceFound[] = [];
  findInPlaces([{ place: slow, source: silent }, mbp], "receipt", (found) => told.push(found), new AbortController().signal);
  await vi.waitFor(() => expect(told).toHaveLength(1), { timeout: 5_000, interval: 20 });
  expect(told[0]).toMatchObject({ place: { id: "computer:mbp" }, more: true, silent: false });
  expect(told[0]!.files).toHaveLength(5);
  await vi.waitFor(() => expect(told).toHaveLength(2), { timeout: 5_000, interval: 20 });
  expect(told[1]).toMatchObject({ place: { id: "picked:1" }, files: [], silent: true });
});
