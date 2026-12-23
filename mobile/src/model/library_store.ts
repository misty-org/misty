import { create } from "zustand";
import { me } from "./chat_store";
import * as sample from "./library_sample";
import type { FileVersion, LibraryFile, LibrarySort } from "./library_types";

export const latest = (file: LibraryFile): FileVersion => file.versions[file.versions.length - 1]!;

type Store = {
  files: LibraryFile[];
  layout: "list" | "grid";
  sort: LibrarySort;
  setLayout: (layout: "list" | "grid") => void;
  setSort: (sort: LibrarySort) => void;
  /** Puts a file on this phone in a Space's Library, and returns its ID. */
  add: (spaceId: string, name: string, source: string, size: number) => string;
  rename: (id: string, name: string) => void;
  /** Takes the file and all its versions away, for everyone. */
  remove: (id: string) => void;
  /** Keeps contents as a version. One sitting saves over its own version instead of making one for each change. */
  save: (id: string, source: string, size: number, version: number) => void;
  /** Brings an older version back as a new one, so nothing after it is lost. */
  restore: (id: string, version: number) => void;
};

let made = 0;

/** Everything the Library reads. It holds sample data until the real client replaces it. */
export const useLibrary = create<Store>((set, get) => {
  const change = (id: string, to: (file: LibraryFile) => LibraryFile) =>
    set({ files: get().files.map((file) => (file.id === id ? to(file) : file)) });
  return {
    files: sample.files,
    layout: "list",
    sort: "updated",
    setLayout: (layout) => set({ layout }),
    setSort: (sort) => set({ sort }),
    add: (spaceId, name, source, size) => {
      const id = `local-file-${++made}`;
      const file: LibraryFile = { id, spaceId, name, createdBy: me, versions: [{ version: 1, size, savedBy: me, at: Date.now(), source }] };
      set({ files: [file, ...get().files] });
      return id;
    },
    rename: (id, name) => change(id, (file) => ({ ...file, name })),
    remove: (id) => set({ files: get().files.filter((file) => file.id !== id) }),
    save: (id, source, size, version) =>
      change(id, (file) => ({
        ...file,
        versions: [...file.versions.filter((item) => item.version !== version), { version, size, savedBy: me, at: Date.now(), source }],
      })),
    restore: (id, version) =>
      change(id, (file) => {
        const old = file.versions.find((item) => item.version === version);
        if (!old) return file;
        return { ...file, versions: [...file.versions, { ...old, version: latest(file).version + 1, savedBy: me, at: Date.now() }] };
      }),
  };
});
