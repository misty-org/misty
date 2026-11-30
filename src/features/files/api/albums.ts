import { invoke } from "@/shared/platform/native_invoke";
import type { FileEntry } from "./disk";
import type { SourceStat } from "./sources";

export type AlbumItemRef =
  { kind: "disk"; path: string } | { kind: "place"; source: string; path: string };

export interface Album {
  id: string;
  name: string;
  count: number;
  cover: AlbumItemRef | null;
}

export type ShownItem =
  | { kind: "disk"; entry: FileEntry }
  | { kind: "source"; source: string; writable: boolean; stat: SourceStat };

export interface LocatedItem {
  item: ShownItem;
  latitude: number;
  longitude: number;
  taken: number | null;
}

export const albumsApi = {
  list: () => invoke<Album[]>("albums_list"),
  create: (name: string) => invoke<string>("albums_create", { name }),
  rename: (id: string, name: string) => invoke<void>("albums_rename", { id, name }),
  remove: (id: string) => invoke<void>("albums_delete", { id }),
  add: (id: string, items: AlbumItemRef[]) => invoke<void>("albums_add", { id, items }),
  take: (id: string, items: AlbumItemRef[]) => invoke<void>("albums_remove", { id, items }),
  items: (id: string) => invoke<ShownItem[]>("albums_items", { id }),
  located: () => invoke<LocatedItem[]>("photos_on_map"),
};

export interface FacePerson {
  id: string;
  name: string;
  hidden: boolean;
  count: number;
  cover: ShownItem | null;
  coverBox: number[];
}

export const peopleApi = {
  list: () => invoke<FacePerson[]>("people_list"),
  rename: (id: string, name: string) => invoke<void>("people_rename", { id, name }),
  hide: (id: string, hidden: boolean) => invoke<void>("people_hide", { id, hidden }),
  merge: (into: string, from: string[]) => invoke<void>("people_merge", { into, from }),
  photos: (id: string) => invoke<ShownItem[]>("people_photos", { id }),
  deleteFaceData: () => invoke<void>("faces_delete_all"),
  caption: (path: string, source?: string) =>
    invoke<string | null>("picture_caption", { path, source: source ?? null }),
};
