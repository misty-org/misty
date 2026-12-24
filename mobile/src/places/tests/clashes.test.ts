import { expect, test } from "vitest";
import { answered, findClashes, settled, type Answers, type Clash } from "../clashes";
import type { FileSource, OpenPlace, PhoneFile } from "../source";

const file = (path: string, more: Partial<PhoneFile> = {}): PhoneFile => ({ path, name: path.split("/").at(-1)!, folder: false, size: 1, modifiedAt: 1, ...more });
const none: Answers = new Map();
const clash = (name: string, replaces = true): Clash => ({ item: file(`/${name}`), there: file(`/In/${name}`), replaces });

const placeWith = (there: PhoneFile, removes: FileSource["removes"]): OpenPlace => ({
  place: { id: "misty", kind: "misty", name: "Misty", root: "/" },
  source: { list: async () => [], contents: async (file) => ({ uri: "", file }), removes, taken: async (files) => new Map(files.map(({ path }) => [path, there])) },
});

test("one answer is for the next name, or for all that can take it", () => {
  const clashes = [clash("a"), clash("b", false), clash("c")];
  expect([...answered(clashes, none, "both", false)]).toEqual([["/a", "both"]]);
  const some = answered(clashes, none, "replace", true);
  // The one that can't be replaced is still to be asked about.
  expect([...some]).toEqual([["/a", "replace"], ["/c", "replace"]]);
  expect([...answered(clashes, some, "skip", true)]).toEqual([["/a", "replace"], ["/c", "replace"], ["/b", "skip"]]);
});

test("what is skipped doesn't go, and two files never take one place", () => {
  const there = file("/In/a");
  const clashes: Clash[] = [clash("s"), { item: file("/x/a"), there, replaces: true }, { item: file("/y/a"), there, replaces: true }];
  const files = [...clashes.map(({ item }) => item), file("/free")];
  const goes = settled(files, clashes, new Map([["/s", "skip"], ["/x/a", "replace"], ["/y/a", "replace"]]));
  expect(goes.files.map(({ path }) => path)).toEqual(["/x/a", "/y/a", "/free"]);
  expect([...goes.over.keys()]).toEqual(["/x/a"]);
});

test.each([
  ["a file for a file", file("/b/a", { size: 2 }), file("/a"), "forever", true],
  ["a folder for a file on the phone", file("/b/a", { folder: true, size: 0 }), file("/a"), "forever", false],
  ["a folder for a file on a computer", file("/b/a", { folder: true, size: 0 }), file("/a"), "trash", true],
  ["the folder it is in", file("/a/a", { folder: true, modifiedAt: 2 }), file("/a", { folder: true }), "trash", false],
  ["the very same file, through another picked folder", file("/b/a"), file("/a"), "forever", false],
  ["what can only be read", file("/b/a", { size: 2 }), file("/a", { readOnly: true }), "forever", false],
] as const)("whether it can replace %s", async (_what, item, there, removes, replaces) => {
  const [found] = await findClashes([item], placeWith(there, removes), "/", true);
  expect(found?.replaces).toBe(replaces);
});

test("a place that can't tell, such as Photos, is never asked about", async () => {
  const { place, source } = placeWith(file("/a"), "forever");
  expect(await findClashes([file("/b/a")], { place, source: { ...source, taken: undefined } }, "/", false)).toEqual([]);
});

test("a storage that keeps what it replaces in its own trash can replace a file with a folder", async () => {
  const { place, source } = placeWith(file("/a"), "forever");
  const [found] = await findClashes([file("/b/a", { folder: true, size: 0 })], { place, source: { ...source, keepsReplaced: true } }, "/", false);
  expect(found?.replaces).toBe(true);
});
