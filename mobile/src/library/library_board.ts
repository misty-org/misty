import { typeOfName } from "@misty/work/files/file_kinds";
import { File } from "expo-file-system";
import { latest, useLibrary } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import type { BoardPlace } from "./BoardViewer";
import { contentsOf, keptFile } from "./contents";
import { kindOf, renamed, titleOf } from "./kinds";
import { makeFile } from "./new_file";
import { shelfOf } from "./shelf";

/** The largest file a board shows from the Library. A page holds it in memory whole. */
const largest = 20_000_000;

const filesOf = (spaceId: string) => useLibrary.getState().files.filter((item) => item.spaceId === spaceId);

/** What a page or a whiteboard in the Library reaches: the files of its own Space, and nothing else. */
export function libraryBoard(file: LibraryFile, openFile: (id: string) => void): BoardPlace {
  return {
    id: file.id,
    title: titleOf(file.name),
    icon: file.icon,
    notebook: file.notebook,
    library: () => {
      const files = filesOf(file.spaceId);
      const shelf = shelfOf(files);
      return files.map((item) => {
        const book = shelf.bookOf(item);
        return { id: item.id, title: titleOf(item.name), kind: kindOf(item.name), icon: item.icon, notebookId: book?.id, onlyYou: Boolean(book?.open && !item.open) };
      });
    },
    rename: (title) => void useLibrary.getState().rename(file.id, renamed(file.name, title.replace(/[/\\]/g, " "))).catch(() => undefined),
    mark: (icon) => void useLibrary.getState().place(file.id, { icon }).catch(() => undefined),
    open: (id) => {
      if (filesOf(file.spaceId).some((item) => item.id === id)) openFile(id);
    },
    // Next to this page, and seen by the same people.
    make: (kind) => {
      const now = useLibrary.getState().files.find((item) => item.id === file.id) ?? file;
      const notebookId = now.notebook ? now.id : now.notebookId;
      return makeFile(file.spaceId, kind, notebookId ? { notebookId, ...(now.notebook ? {} : { shared: now.shared === true }) } : { shared: now.open === true });
    },
    // What is dropped into a page is in no list, and as private as the page.
    keep: async (name, data) => {
      const to = keptFile(name);
      await to.write(data, { encoding: "base64" });
      return { id: await useLibrary.getState().add(file.spaceId, name, to.uri, to.size, { pageId: file.id }), name };
    },
    read: async (id) => {
      const found = filesOf(file.spaceId).find((item) => item.id === id) ?? (await useLibrary.getState().attached(file.spaceId, id));
      const version = latest(found);
      if (version.size > largest) return null;
      return `data:${typeOfName(found.name)};base64,${await new File(await contentsOf(found, version)).base64()}`;
    },
  };
}
