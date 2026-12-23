import { File } from "expo-file-system";
import { beforeEach, expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));

import { useCopies } from "../copies";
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
    contents: async () => "",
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

beforeEach(() => useCopies.setState({ copies: [] }));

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
  const source: FileSource = { list: async () => [], contents: async () => "", save: async (over, uri) => (saved.push(await new File(uri).text()), over) };
  await findUnsaved([], () => source);
  expect(useCopies.getState().copies).toHaveLength(0);
  await findUnsaved([place], () => source);
  await findUnsaved([place], () => source);
  expect(useCopies.getState().copies).toHaveLength(1);
  useCopies.getState().copies[0]!.again!.act();
  await vi.waitFor(() => expect(saved).toEqual(["from before"]));
});
