import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import {
  albumsAPI,
  onFilesEvent,
  sourcesEvent,
  type Album,
  type AlbumItemRef,
} from "@/features/file-access";
import { messageOf } from "@/features/file-manager/format";

interface AlbumsStore {
  albums: Album[] | null;
  naming: { adding: AlbumItemRef[] } | null;
  load(): void;
  startNew(adding?: AlbumItemRef[]): void;
  stopNaming(): void;
  add(id: string, items: AlbumItemRef[]): void;
  take(id: string, items: AlbumItemRef[]): void;
}

let following = false;

export const useAlbums = create<AlbumsStore>((set, get) => ({
  albums: null,
  naming: null,
  load() {
    if (!following) {
      following = true;
      onFilesEvent(sourcesEvent, () => get().load());
    }
    void albumsAPI.list().then(
      (albums) => set({ albums }),
      () => set({ albums: [] }),
    );
  },
  startNew(adding = []) {
    set({ naming: { adding } });
  },
  stopNaming() {
    set({ naming: null });
  },
  add(id, items) {
    if (!items.length) return;
    void albumsAPI
      .add(id, items)
      .catch((cause) =>
        notify({ message: messageOf(cause, "Couldn't add to the album."), tone: "error" }),
      );
  },
  take(id, items) {
    if (!items.length) return;
    void albumsAPI.take(id, items).catch((cause) =>
      notify({
        message: messageOf(cause, "Couldn't take that out of the album."),
        tone: "error",
      }),
    );
  },
}));

export async function createAlbum(name: string, adding: AlbumItemRef[]) {
  const id = await albumsAPI.create(name.trim());
  if (adding.length) await albumsAPI.add(id, adding);
  return id;
}
