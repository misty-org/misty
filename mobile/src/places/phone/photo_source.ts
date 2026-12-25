import type * as Library from "expo-media-library";
import { Platform } from "react-native";
import { FilesProblem, type FileSource, type PhoneFile } from "@/places/source";
import { phoneWord } from "@/shell/this_phone";
import type { Folders } from "../../../modules/folders";
import { followed } from "./folder_source";
import { locatedIn, photoFacts } from "./photo_facts";
import { keepableName, root } from "./paths";
import { explained, problem, unlessStopped } from "./problems";

export type PhotoAccess = "unasked" | "some" | "all" | "denied";

export const accessFrom = ({ status, accessPrivileges }: { status: string; accessPrivileges?: string }): PhotoAccess =>
  status === "undetermined" ? "unasked" : status !== "granted" ? "denied" : accessPrivileges === "limited" ? "some" : "all";

const android = process.env.EXPO_OS === "android";
/** From Android 11 the system puts its own question before a photo is deleted, and knows which ones are favorites, as iOS does. */
const older = android && Number(Platform.Version) < 30;

const refusals: Partial<Record<PhotoAccess, string>> = {
  unasked: "Allow access to your photos to see them here.",
  denied: `Misty isn't allowed to see your photos. You can change that in ${android ? `this ${phoneWord}'s settings` : "iOS Settings"}, under Misty, Photos.`,
};

const shelf = (path: string, name: string): PhoneFile => ({ path, name, folder: true, size: 0, modifiedAt: 0, readOnly: true });
/** The shelf with every photo, the newest first. */
export const everything = "all";
const favorites = "favorites";
const videos = "videos";
const inAlbum = "album/";

/** Pictures asked for at once. Enough to be quick, and few enough that a large library doesn't fill the memory. */
const page = 1000;
/** And asked for first: enough to fill the screen, so the first ones show at once. */
const firstPage = 100;

type Pages<Item> = { first?: number; count?: number; signal?: AbortSignal; arrived?: (items: Item[]) => void };

/**
 * Everything `next` gives, asked for in steps. Something added meanwhile moves the rest along, so one can come twice.
 * `arrived` is given all there is so far. That is twice as much each time, because every list it gets is drawn anew.
 */
export async function inPages<Item extends { id: string }>(
  next: (from: number, count: number) => Promise<Item[]>,
  { first = firstPage, count = page, signal, arrived }: Pages<Item> = {},
) {
  const all = new Map<string, Item>();
  let told = 0;
  for (let from = 0, asked = first; ; from += asked, asked = count) {
    if (signal?.aborted) throw problem("stopped", "");
    const items = await next(from, asked);
    for (const item of items) all.set(item.id, item);
    if (items.length < asked) return [...all.values()];
    if (all.size < told * 2) continue;
    told = all.size;
    arrived?.([...all.values()]);
  }
}

/** The date is when it was taken, which is what Photos sorts by. Photos doesn't say how large a file is. */
export const pictureFrom = (item: Pick<Library.AssetMetadata, "id" | "filename" | "mediaType" | "creationTime" | "modificationTime">): PhoneFile => ({
  path: item.id,
  name: item.filename || (item.mediaType === "video" ? "Video" : "Photo"),
  folder: false,
  size: 0,
  modifiedAt: item.creationTime ?? item.modificationTime ?? 0,
});

/** Photos. Albums are its folders, and "All photos" holds everything. */
export function photoSource(library: typeof Library, native: Folders, access: () => Promise<PhotoAccess>): FileSource {
  const { Album, Asset, AssetField, MediaType, Query } = library;
  const allowed = async () => {
    const now = await access();
    const refusal = refusals[now];
    if (refusal) throw new FilesProblem(`photos_${now}`, refusal);
    return now;
  };
  const shelves = async () => {
    const first = [shelf(everything, "All photos"), ...(older ? [] : [shelf(favorites, "Favorites")]), shelf(videos, "Videos")];
    // iOS only names the albums to an app that may see everything.
    if ((await allowed()) === "some") return first;
    return [...first, ...(await Album.getAlbumsMetadata()).map(({ id, title }) => shelf(inAlbum + id, title || "Album"))];
  };
  const pictures = async (path: string, signal?: AbortSignal, arrived?: (files: PhoneFile[]) => void) => {
    await allowed();
    const next = (from: number, count: number) => {
      const query = new Query().orderBy({ key: AssetField.CREATION_TIME, ascending: false }).offset(from).limit(count);
      if (path === favorites) query.eq(AssetField.IS_FAVORITE, true);
      if (path === videos) query.eq(AssetField.MEDIA_TYPE, MediaType.VIDEO);
      if (path.startsWith(inAlbum)) query.album(new Album(path.slice(inAlbum.length)));
      return query.exeForMetadata();
    };
    const items = await inPages(next, { signal, arrived: (some) => !signal?.aborted && arrived?.(some.map(pictureFrom)) });
    return items.map(pictureFrom);
  };
  return {
    list: (path, signal, more) =>
      unlessStopped(explained(path === root ? shelves() : pictures(path, signal, more?.arrived), "Photos"), signal),
    // expo-image asks Photos itself for a picture of the size it is shown at.
    thumbnail: async (file) => (file.folder ? undefined : file.path),
    facts: async (file) => {
      await allowed();
      return explained(photoFacts(new Asset(file.path)), file.name);
    },
    located: async (told, signal) => unlessStopped(explained(locatedIn(await pictures(everything, signal), (id) => new Asset(id).getLocation(), told, signal), "Photos"), signal),
    contents: (file, progress, signal) => {
      const id = file.path.replace(/^ph:\/\//, "");
      const bring = followed(native, (job) => native.bringPhoto(id, keepableName(file.name), job), (part) => progress?.(Math.round(part * 100), 100), signal);
      return unlessStopped(explained(bring, file.name).then(({ uri, part }) => ({ uri, file, part })), signal);
    },
    removes: "forever",
    phoneAsks: !older,
    remove: async (files) => {
      await allowed();
      try {
        await Asset.delete(files.filter(({ folder }) => !folder).map(({ path }) => new Asset(path)));
      } catch (error) {
        // How each system says that the person answered no to its question.
        if (android ? /grant/i.test(String(error)) : /\b3072\b/.test(String(error))) throw new FilesProblem("stopped", "Nothing was deleted.");
        throw new FilesProblem("failed", "Photos couldn't delete this. Try again.");
      }
    },
    add: async (uri, name, into, _progress, signal) => {
      await allowed();
      if (signal?.aborted) throw problem("stopped", "");
      try {
        const added = await Asset.create(uri, into.startsWith(inAlbum) ? new Album(into.slice(inAlbum.length)) : undefined);
        const [filename, creationTime] = await Promise.all([added.getFilename(), added.getCreationTime()]);
        return pictureFrom({ id: added.id, filename, creationTime, mediaType: MediaType.IMAGE, modificationTime: null });
      } catch {
        throw new FilesProblem("failed", `“${name}” couldn't be added. Photos only keeps pictures and videos.`);
      }
    },
  };
}
