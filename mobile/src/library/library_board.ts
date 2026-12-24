import { typeOfName } from "@misty/work/files/file_kinds";
import { File } from "expo-file-system";
import { latest, useLibrary } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import type { BoardPlace } from "./BoardViewer";
import { contentsOf, keptFile } from "./contents";
import { kindOf, renamed, titleOf } from "./kinds";

/** The largest file a board shows from the Library. A page holds it in memory whole. */
const largest = 20_000_000;

/** What a board in the Library reaches: the files of its own Space, and nothing else. */
export function libraryBoard(file: LibraryFile, openFile: (id: string) => void): BoardPlace {
  const here = () => useLibrary.getState().files.filter((item) => item.spaceId === file.spaceId);
  return {
    id: file.id,
    title: titleOf(file.name),
    canvases: () =>
      here()
        .filter((item) => item.id !== file.id && kindOf(item.name) === "canvas")
        .map((item) => ({ id: item.id, name: titleOf(item.name), at: new Date(latest(item).at).toISOString() })),
    rename: (title) => void useLibrary.getState().rename(file.id, renamed(file.name, title.replace(/[/\\:]/g, "-"))).catch(() => undefined),
    open: (id) => {
      if (here().some((item) => item.id === id)) openFile(id);
    },
    // What is dropped into a board goes to the same Library, so it has versions and an owner like any file.
    keep: async (name, data) => {
      const to = keptFile(name);
      await to.write(data, { encoding: "base64" });
      return { id: await useLibrary.getState().add(file.spaceId, name, to.uri, to.size), name };
    },
    read: async (id) => {
      const found = here().find((item) => item.id === id);
      const version = found && latest(found);
      if (!found || !version || version.size > largest) return null;
      return `data:${typeOfName(found.name)};base64,${await new File(await contentsOf(found, version)).base64()}`;
    },
  };
}
