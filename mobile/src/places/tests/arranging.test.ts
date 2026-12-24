import { beforeEach, expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));

import { everything, passes } from "../file_words";
import { allTags, dropKept, fitsAlbum, followKept, forgetKept, isStarred, label, makeAlbum, noteOpened, putInAlbum, star, tagsOf, useKept } from "../kept_items";
import type { PhoneFile } from "../source";
import { mergeSteps, sortedInto } from "../tools/arrange";
import type { Grown } from "../tools/walk";

const file = (path: string, more: Partial<PhoneFile> = {}): PhoneFile => ({ path, name: path.slice(path.lastIndexOf("/") + 1), folder: false, size: 1, modifiedAt: 1, ...more });
const folder = (path: string) => file(path, { folder: true, size: 0 });
const grown = (at: PhoneFile, ...inside: Grown[]): Grown => ({ file: at, inside, bytes: 0, items: inside.length });

beforeEach(() => useKept.setState({ starred: [], recent: [], albums: [], tagged: [] }));

test("stars, labels, albums and recent files follow a folder that got another name", () => {
  const photo = file("/Trip/a.jpg");
  const near = file("/Trips/b.jpg");
  star("one", [photo, near], true);
  star("two", [photo], true);
  label("one", [photo], { name: "Red", color: 6 }, true);
  noteOpened("one", photo);
  const album = makeAlbum("Summer");
  putInAlbum(album, "one", [photo, photo, file("/notes.md")]);
  followKept("one", { path: "/Trip", name: "Trip" }, { path: "/Journey", name: "Journey" });
  const now = useKept.getState();
  expect(isStarred(now, "one", "/Journey/a.jpg")).toBe(true);
  // A folder whose name only starts the same stays, and so does the same path in another place.
  expect(isStarred(now, "one", "/Trips/b.jpg")).toBe(true);
  expect(isStarred(now, "two", "/Trip/a.jpg")).toBe(true);
  expect(tagsOf(now, "one", "/Journey/a.jpg")).toEqual([{ name: "Red", color: 6 }]);
  expect(now.recent[0]!.file.path).toBe("/Journey/a.jpg");
  // Only pictures and videos go into an album, each once.
  expect(now.albums[0]!.items.map((item) => item.file.path)).toEqual(["/Journey/a.jpg"]);
});

test("what was deleted for good or belonged to a place that is gone is forgotten", () => {
  star("one", [file("/Trip/a.jpg"), file("/b.jpg")], true);
  star("two", [file("/b.jpg")], true);
  dropKept("one", ["/Trip"]);
  expect(useKept.getState().starred.map(({ placeId, file: { path } }) => `${placeId}${path}`).sort()).toEqual(["one/b.jpg", "two/b.jpg"]);
  forgetKept((id) => id === "two");
  expect(useKept.getState().starred).toHaveLength(1);
});

test("a label comes off again and is counted by its files", () => {
  const red = { name: "Red", color: 6 };
  label("one", [file("/a.md"), file("/b.md")], red, true);
  expect(allTags(useKept.getState())).toEqual([{ ...red, count: 2 }]);
  label("one", [file("/a.md")], red, false);
  expect(allTags(useKept.getState())).toEqual([{ ...red, count: 1 }]);
  expect(fitsAlbum(folder("/Trip"))).toBe(false);
});

test("a filter asks for the kind and for one of the labels", () => {
  const now = Date.now();
  const photo = file("/a.jpg", { modifiedAt: now });
  expect(passes(photo, everything, [], now)).toBe(true);
  expect(passes(folder("/Trip"), { ...everything, kinds: ["folder"] }, [], now)).toBe(true);
  expect(passes(photo, { ...everything, kinds: ["folder"] }, [], now)).toBe(false);
  expect(passes(photo, { ...everything, tags: ["Red", "Blue"] }, [{ name: "Blue" }], now)).toBe(true);
  expect(passes(photo, { ...everything, tags: ["Red"] }, [], now)).toBe(false);
});

test("files are sorted into the folders that a computer would use", () => {
  const at = new Date(2026, 11, 3).getTime();
  expect(sortedInto(file("/a.HEIC"), "kind", "month")).toBe("Pictures");
  expect(sortedInto(file("/a.xyz"), "kind", "month")).toBe("Other");
  expect(sortedInto(file("/a.pdf"), "extension", "month")).toBe("PDF");
  expect(sortedInto(file("/a.pdf", { modifiedAt: 0 }), "modified", "month")).toBe("Undated");
  expect(sortedInto(file("/a.pdf", { modifiedAt: at }), "modified", "year")).toBe("2026");
});

test("a merge replaces only what the choice allows, and goes into folders that both have", () => {
  const from = grown(folder("/A"), grown(file("/A/new.md")), grown(file("/A/old.md", { modifiedAt: 5 })), grown(folder("/A/Sub"), grown(file("/A/Sub/x.md", { modifiedAt: 9 }))));
  const there = file("/B/old.md", { modifiedAt: 8 });
  const deeper = file("/B/Sub/x.md", { modifiedAt: 2 });
  const to = grown(folder("/B"), grown(there), grown(folder("/B/Sub"), grown(deeper)));
  const newer = mergeSteps(from, to, "/B", "keep-newer");
  expect(newer.skipped).toBe(1);
  expect(newer.steps.map(({ file: { path }, to: into, over }) => [path, into, over?.path])).toEqual([
    ["/A/new.md", "/B", undefined],
    ["/A/Sub/x.md", "/B/Sub", "/B/Sub/x.md"],
  ]);
  expect(mergeSteps(from, to, "/B", "skip").steps).toHaveLength(1);
  expect(mergeSteps(from, to, "/B", "keep-both").steps.every(({ over }) => !over)).toBe(true);
  expect(mergeSteps(from, to, "/B", "replace").steps.filter(({ over }) => over)).toHaveLength(2);
});
