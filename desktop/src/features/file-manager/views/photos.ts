import { sourcesAPI, type ShownItem } from "@/features/file-access";
import { invoke } from "@/shared/platform/native_invoke";
import {
  shownItem,
  sourceItem,
  type FileItem,
  type FilesPlace,
} from "@/features/file-manager/model";

type PhotosPlace = Extract<FilesPlace, { kind: "source" }>;

/** The pictures and videos of every added place in one list, newest first. */
export const everyPhoto: PhotosPlace = {
  kind: "source",
  source: "all",
  name: "All photos and videos",
  path: "",
  writable: false,
  photos: true,
};

export async function photosIn(place: PhotosPlace): Promise<FileItem[]> {
  if (place.source !== everyPhoto.source)
    return (await sourcesAPI.byDate(place.source)).map((stat) =>
      sourceItem(place.source, stat, place.writable),
    );
  const found = await invoke<{ item: ShownItem; taken: number | null }[]>("sources_by_date", {
    id: place.source,
  });
  return found.map(({ item, taken }) => {
    const shown = shownItem(item);
    return { ...shown, modifiedMs: taken ?? shown.modifiedMs };
  });
}
