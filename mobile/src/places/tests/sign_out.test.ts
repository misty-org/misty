import { File } from "expo-file-system";
import { beforeEach, expect, test, vi } from "vitest";

const kept = vi.hoisted(() => ({ added: [] as { name: string; words: string }[], full: false, none: false, forgotten: 0 }));
vi.mock("expo-file-system", () => import("./phone_files"));
vi.mock("expo-image", () => ({ Image: { clearMemoryCache: async () => true, clearDiskCache: async () => true } }));
vi.mock("@/library/contents", () => ({ dropPages: () => undefined }));
vi.mock("../file_places", () => ({ forgetSources: () => kept.forgotten++ }));
vi.mock("../phone", () => ({
  mistyFolder: () => (kept.none ? undefined : {
    place: { id: "misty", kind: "misty", name: "Misty", root: "/" },
    source: {
      add: async (uri: string, name: string) => {
        if (kept.full) throw new Error("There isn't enough room.");
        kept.added.push({ name, words: await new File(uri).text() });
      },
    },
  }),
}));

import { useCopies } from "../copy_list";
import { listKeeper, makeFileKeeper } from "../file_keeper";
import { useFiles } from "../files_store";
import { star, useKept } from "../kept_items";
import { knownFolder, rememberFolder } from "../known_folders";
import { openedFile, unsavedFile, unsavedFiles } from "../phone_cache";
import { usePins } from "../pins";
import { forgetComputers } from "../sign_out";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile } from "../source";
import { forgetUnsaved, noteUnsaved, offerUnsaved } from "../unsaved";

const file: PhoneFile = { path: "/Notes/a.md", name: "a.md", folder: false, size: 1, modifiedAt: 1 };
const mini: FilePlace = { id: "computer:mini", kind: "computer", name: "Mac mini", root: "", computerId: "mini" };
const nowhere: FileSource = { list: async () => [], contents: async (file) => ({ uri: "", file }) };

async function change(placeId: string, words: string) {
  const contents = unsavedFile("a.md");
  await contents.write(words);
  const unsaved = { placeId, file, folder: "/Notes", uri: contents.uri };
  await noteUnsaved(unsaved);
  return unsaved;
}

beforeEach(() => {
  useCopies.setState({ copies: [] });
  Object.assign(kept, { added: [], full: false, none: false, forgotten: 0 });
  for (const item of unsavedFiles()) if (!item.name.endsWith(".json")) forgetUnsaved(item.uri);
});

test("clears what came from computers, and nothing of the phone's own", async () => {
  await openedFile("k", "a.pdf").write("contents");
  rememberFolder("computer:mini", "/", false, [file]);
  rememberFolder("misty", "/", false, [file]);
  useFiles.getState().setView("computer:mini", { layout: "grid" });
  useFiles.getState().setView("misty", { layout: "grid" });
  usePins.setState({ pins: { "computer:mini": [{ path: "/Notes", name: "Notes" }] } });
  star("computer:mini", [file], true);
  star("misty", [file], true);
  expect(await forgetComputers()).toEqual([]);
  expect(usePins.getState().pins).toEqual({});
  expect(useKept.getState().starred.map(({ placeId }) => placeId)).toEqual(["misty"]);
  expect(openedFile("k", "a.pdf").exists).toBe(false);
  expect(knownFolder("computer:mini", "/", false)).toBeUndefined();
  expect(knownFolder("misty", "/", false)).toHaveLength(1);
  expect(useFiles.getState().views).toEqual({ misty: { layout: "grid" } });
  expect(kept.forgotten).toBe(1);
});

test("a change that isn't saved stops it until the person has chosen", async () => {
  const unsaved = await change("computer:mini", "mine");
  offerUnsaved(mini, nowhere, unsaved, "Mac mini is asleep or offline.", false);
  expect(await forgetComputers()).toEqual(["a.md"]);
  expect(kept.forgotten).toBe(0);
  expect(useCopies.getState().copies).toHaveLength(1);
  expect(new File(unsaved.uri).exists).toBe(true);

  kept.full = true;
  await expect(forgetComputers("keep")).rejects.toThrow("enough room");
  expect(new File(unsaved.uri).exists).toBe(true);
  expect(kept.forgotten).toBe(0);

  kept.full = false;
  expect(await forgetComputers("keep")).toEqual([]);
  expect(kept.added).toEqual([{ name: "a (my changes).md", words: "mine" }]);
  expect(unsavedFiles()).toHaveLength(0);
  expect(useCopies.getState().copies).toHaveLength(0);
});

test("discarding leaves a change to one of the phone's own files alone", async () => {
  await change("computer:mini", "theirs");
  const own = await change("picked:1", "own");
  expect(await forgetComputers("discard")).toEqual([]);
  expect(kept.added).toEqual([]);
  expect(unsavedFiles().map((item) => item.name).sort()).toEqual([new File(own.uri).name, `${new File(own.uri).name}.json`].sort());
});

test("an open file gets its last change saved first", async () => {
  const saved: string[] = [];
  let away = false;
  const source: FileSource = {
    ...nowhere,
    save: async (over, uri) => {
      if (away) throw new FilesProblem("asleep", "Mac mini is asleep or offline.");
      saved.push(await new File(uri).text());
      return over;
    },
  };
  const keeper = makeFileKeeper({ place: mini, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: () => undefined }), () => false);
  const close = listKeeper(mini.id, keeper);
  const write = (words: string) =>
    keeper.changed(async (uri) => {
      await new File(uri).write(words);
      return words.length;
    });
  write("one");
  expect(await forgetComputers()).toEqual([]);
  expect(saved).toEqual(["one"]);
  away = true;
  write("two");
  expect(await forgetComputers()).toEqual(["a.md"]);
  expect(await forgetComputers("keep")).toEqual([]);
  expect(kept.added).toEqual([{ name: "a (my changes).md", words: "two" }]);
  close();
});

test("where Misty has no folder of its own, a change to keep stays in its storage", async () => {
  kept.none = true;
  const unsaved = await change("computer:mini", "mine");
  offerUnsaved(mini, nowhere, unsaved, "Mac mini is asleep or offline.", false);
  expect(await forgetComputers("keep")).toEqual([]);
  expect(kept.forgotten).toBe(1);
  expect(useCopies.getState().copies).toHaveLength(0);
  expect(await new File(unsaved.uri).text()).toBe("mine");
});

test("a last change that can't be written down can be tried again after its page is closed", async () => {
  let full = true;
  const saved: string[] = [];
  const source: FileSource = { ...nowhere, save: async (over, uri) => (saved.push(await new File(uri).text()), over) };
  const keeper = makeFileKeeper({ place: mini, source, file, folder: "/Notes" }, () => ({ onSaved: () => undefined, onProblem: () => undefined }), () => true);
  keeper.changed(async (uri) => {
    if (full) throw new Error("There isn't enough room.");
    await new File(uri).write("last words");
    return 10;
  });
  await keeper.flush();
  const [row] = useCopies.getState().copies;
  expect(row).toMatchObject({ state: "failed", loses: { title: "Discard your changes?" } });
  expect(useCopies.getState().copies).toHaveLength(1);
  full = false;
  row!.again!.act();
  await vi.waitFor(() => expect(saved).toEqual(["last words"]));
  expect(useCopies.getState().copies).toHaveLength(0);
});
