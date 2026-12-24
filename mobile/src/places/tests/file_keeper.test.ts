import { File } from "expo-file-system";
import { beforeEach, expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));
const phone = vi.hoisted(() => ({ misty: undefined as unknown, known: false }));
vi.mock("../phone", () => ({ mistyFolder: () => phone.misty, pickedKnown: () => phone.known }));

import { useCopies } from "../copy_list";
import { makeFileKeeper, type Told } from "../file_keeper";
import { unsavedFile, unsavedFiles } from "../phone_cache";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile } from "../source";
import { findUnsaved } from "../unsaved";

const file: PhoneFile = { path: "/Notes/a.md", name: "a.md", folder: false, size: 1, modifiedAt: 1 };
const place: FilePlace = { id: "misty", kind: "misty", name: "Misty", root: "/" };

/** A place that saves what it is given, or fails as it is told to. */
function start(fails: () => FilesProblem | undefined = () => undefined) {
  const saved: string[] = [];
  const added: { name: string; into: string; words: string }[] = [];
  const told = { saved: [] as PhoneFile[], problems: [] as Parameters<Told["onProblem"]>[0][] };
  const page = { left: false };
  const source: FileSource = {
    list: async () => [],
    contents: async (file) => ({ uri: "", file }),
    save: async (over, uri) => {
      const failure = fails();
      if (failure) throw failure;
      saved.push(await new File(uri).text());
      return { ...over, modifiedAt: over.modifiedAt + 1 };
    },
    add: async (uri, name, into) => {
      added.push({ name, into, words: await new File(uri).text() });
      return { ...file, path: `${into}/${name}`, name };
    },
  };
  const keeper = makeFileKeeper(
    { place, source, file, folder: "/Notes" },
    () => ({ onSaved: (now) => told.saved.push(now), onProblem: (problem) => told.problems.push(problem) }),
    () => page.left,
  );
  const write = (words: string) =>
    keeper.changed(async (uri) => {
      await new File(uri).write(words);
      return words.length;
    });
  return { keeper, write, saved, added, told, page };
}

beforeEach(() => {
  useCopies.setState({ copies: [] });
  Object.assign(phone, { misty: undefined, known: false });
});

const later = (words: string) => async (uri: string) => {
  await new File(uri).write(words);
  return words.length;
};
/** What is written down on this phone, without the notes. */
const drafts = async () => Promise.all(unsavedFiles().filter((kept) => !kept.name.endsWith(".json")).map((kept) => new File(kept.uri).text()));

test("many changes in a row are saved once, and nothing is left behind", async () => {
  const { keeper, write, saved } = start();
  write("one");
  write("two");
  await keeper.flush();
  await keeper.flush();
  expect(saved).toEqual(["two"]);
  expect(unsavedFiles()).toHaveLength(0);
});

test("a save waits for work that is still on its way into the file", async () => {
  const { keeper, write, saved } = start();
  let arrive = () => {};
  void keeper.hold(new Promise<void>((resolve) => (arrive = resolve))).then(() => write("whole"));
  const closed = keeper.flush();
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(saved).toEqual([]);
  arrive();
  await closed;
  expect(saved).toEqual(["whole"]);
});

test("a file that changed meanwhile keeps both", async () => {
  const { keeper, write, saved, added, told } = start(() => new FilesProblem("changed", ""));
  write("mine");
  await keeper.flush();
  expect(told.problems.at(-1)).toMatchObject({ changed: true });
  await keeper.both();
  expect(added).toEqual([{ name: "a (my changes).md", into: "/Notes", words: "mine" }]);
  expect(saved).toEqual([]);
  expect(told.saved.at(-1)).toMatchObject({ name: "a (my changes).md" });
  expect(told.problems.at(-1)).toBeUndefined();
});

test("changes that can't be saved as the page closes stay on the list until they are", async () => {
  let away = true;
  const { keeper, write, saved, page } = start(() => (away ? new FilesProblem("asleep", "Mac mini is asleep or offline.") : undefined));
  write("late");
  page.left = true;
  await keeper.flush();
  const waiting = useCopies.getState().copies.at(-1)!;
  expect(waiting).toMatchObject({ label: "Your changes to “a.md” aren't saved", problem: "Mac mini is asleep or offline." });
  expect(unsavedFiles().length).toBeGreaterThan(0);
  away = false;
  waiting.again!.act();
  await vi.waitFor(() => expect(saved).toEqual(["late"]));
  await vi.waitFor(() => expect(unsavedFiles()).toHaveLength(0));
  expect(useCopies.getState().copies).toHaveLength(0);
});

test("a deleted file isn't saved again", async () => {
  const { keeper, write, saved } = start();
  write("gone");
  keeper.drop();
  await keeper.flush();
  expect(saved).toEqual([]);
});

test("changes that were left when Misty was closed are listed once their folder is there", async () => {
  const kept = unsavedFile("b.md");
  await kept.write("from before");
  // Its note sits beside it, wherever the app's folders are now.
  await new File(`${kept.uri}.json`).write(JSON.stringify({ placeId: "misty", file, folder: "/", uri: "/an/older/place" }));
  const saved: string[] = [];
  const source: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }), save: async (over, uri) => (saved.push(await new File(uri).text()), over) };
  await findUnsaved([], () => source);
  expect(useCopies.getState().copies).toHaveLength(0);
  await findUnsaved([place], () => source);
  await findUnsaved([place], () => source);
  expect(useCopies.getState().copies).toHaveLength(1);
  useCopies.getState().copies[0]!.again!.act();
  await vi.waitFor(() => expect(saved).toEqual(["from before"]));
});

test("what is typed while a save hangs is written down at once, and saved after it", async () => {
  const finish: (() => void)[] = [];
  const saved: string[] = [];
  const over: PhoneFile[] = [];
  const source: FileSource = {
    list: async () => [],
    contents: async (file) => ({ uri: "", file }),
    save: async (old, uri) => {
      over.push(old);
      saved.push(await new File(uri).text());
      await new Promise<void>((resolve) => finish.push(resolve));
      return { ...old, modifiedAt: old.modifiedAt + 1 };
    },
  };
  const keeper = makeFileKeeper({ place, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: () => undefined }), () => false);
  keeper.changed(later("first"));
  void keeper.flush();
  await vi.waitFor(() => expect(finish).toHaveLength(1));
  keeper.changed(later("first and second"));
  const closed = keeper.saved();
  await vi.waitFor(async () => expect(await drafts()).toContain("first and second"));
  expect(saved).toEqual(["first"]);
  finish[0]!();
  await vi.waitFor(() => expect(finish).toHaveLength(2));
  finish[1]!();
  await expect(closed).resolves.toMatchObject({ modifiedAt: 3 });
  expect(saved).toEqual(["first", "first and second"]);
  expect(over.map(({ modifiedAt }) => modifiedAt)).toEqual([1, 2]);
  expect(unsavedFiles()).toHaveLength(0);
});

test("a new name doesn't hide that the file changed since it was opened", async () => {
  const over: PhoneFile[] = [];
  const source: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }), save: async (old) => (over.push(old), old) };
  const keeper = makeFileKeeper({ place, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: () => undefined }), () => false);
  keeper.follow({ ...file, path: "/Notes/b.md", name: "b.md", size: 90, modifiedAt: 90 });
  keeper.changed(later("mine"));
  await keeper.flush();
  expect(over).toEqual([{ ...file, path: "/Notes/b.md", name: "b.md" }]);
});

test("a file that isn't there any more keeps both, in Misty's folder when its own is gone", async () => {
  const kept: string[] = [];
  phone.misty = { place, source: { add: async (uri: string, name: string, into: string) => (kept.push(`${into}${name}: ${await new File(uri).text()}`), { ...file, name }) } };
  const problems: Parameters<Told["onProblem"]>[0][] = [];
  const gone = () => Promise.reject(new FilesProblem("gone", "It isn't there any more."));
  const picked: FilePlace = { id: "picked:1", kind: "picked", name: "Docs", root: "/" };
  const source: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }), save: gone, add: gone };
  const keeper = makeFileKeeper({ place: picked, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: (problem) => problems.push(problem) }), () => false);
  keeper.changed(later("mine"));
  await expect(keeper.saved()).resolves.toBeUndefined();
  expect(problems.at(-1)).toEqual({ message: "“a.md” was moved or deleted in Docs while you were editing it.", changed: true });
  await keeper.both();
  expect(kept).toEqual(["/a (my changes).md: mine"]);
  expect(problems.at(-1)).toMatchObject({ changed: false, message: expect.stringContaining("in Misty, because its folder is gone") });
  expect(unsavedFiles()).toHaveLength(0);
});

test("a save that lost its answer knows its own version again", async () => {
  const asked: unknown[] = [];
  const source: FileSource = {
    list: async () => [],
    contents: async (file) => ({ uri: "", file }),
    save: async (old, _uri, sent) => {
      asked.push(sent);
      if (asked.length === 1) throw new FilesProblem("timeout", "Mac mini didn't answer.", null, { size: 4, modifiedAt: 7 });
      return old;
    },
  };
  const keeper = makeFileKeeper({ place, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: () => undefined }), () => false);
  keeper.changed(later("mine"));
  await keeper.flush();
  await expect(keeper.saved()).resolves.toEqual(file);
  expect(asked).toEqual([[], [{ size: 4, modifiedAt: 7 }]]);
});

test("a change to a file in a folder that left Files is offered for Misty's folder", async () => {
  const kept = unsavedFile("c.md");
  await kept.write("still here");
  await new File(`${kept.uri}.json`).write(JSON.stringify({ placeId: "picked:old", file: { ...file, name: "c.md" }, folder: "/Sub", uri: kept.uri }));
  vi.resetModules();
  const again = await import("../unsaved");
  const { useCopies: list } = await import("../copy_list");
  const added: string[] = [];
  const source: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }), add: async (_uri, name, into) => (added.push(into + name), file) };
  await again.findUnsaved([place], () => source);
  expect(list.getState().copies).toHaveLength(0);
  phone.known = true;
  await again.findUnsaved([place], () => source);
  expect(list.getState().copies).toMatchObject([{ again: { label: "Keep both" } }]);
  list.getState().copies[0]!.again!.act();
  await vi.waitFor(() => expect(added).toEqual(["/c (my changes).md"]));
});
