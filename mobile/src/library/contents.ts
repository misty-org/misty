import { isPdf } from "@misty/work/files/file_kinds";
import { Directory, File, FileMode, Paths } from "expo-file-system";
import { createVideoPlayer, type VideoThumbnail } from "expo-video";
import { useEffect, useState } from "react";
import { privateFolder } from "@/model/private_folder";
import { latest, useLibrary } from "@/model/library_store";
import type { FileVersion, LibraryFile } from "@/model/library_types";
import { OfficeFile, drawPdfPage, drawSheet } from "../../modules/office";
import { shownWith, type Shown } from "./kinds";

const folder = (parent: Directory, name: string) => {
  const made = new Directory(parent, name);
  if (!made.exists) made.create({ intermediates: true });
  return made;
};
let count = 0;

/** A name no other picture has, in a folder iOS may empty when it needs the room. */
export const pictureFile = (name: string) => new File(folder(Paths.cache, "library"), `${name}.png`);
export const dropFile = (uri: string) => {
  const file = new File(uri);
  if (file.exists) file.delete();
};
const coverStart = "cover-";
/** Forgets the pictures of the pages of opened files. A file that is opened again has them drawn again. */
export function dropPages() {
  const pictures = folder(Paths.cache, "library").list();
  for (const item of pictures) if (item instanceof File && !item.name.startsWith(coverStart)) item.delete();
}
/** Where another computer's file is only while it is open here. */
export const passingFile = (name: string) =>
  new File(folder(Paths.cache, "opened"), `${Date.now()}-${++count}${/\.[^.]+$/.exec(name)?.[0] ?? ""}`);
/** Where a file this phone makes or changes is kept. iOS's Files app doesn't show it there. */
export const keptFile = (name: string) => {
  const extension = /\.[^.]+$/.exec(name)?.[0] ?? "";
  return new File(folder(privateFolder, "library"), `${Date.now()}-${++count}${extension}`);
};

/** The address of a version's contents on this phone, downloading from the server if not cached locally. */
export async function contentsOf(file: LibraryFile, version: FileVersion): Promise<string> {
  if (typeof version.source === "string") {
    const local = new File(version.source);
    if (local.exists) return version.source;
  }
  return useLibrary.getState().downloadContent(file.spaceId, file.id, version.version, file.name);
}

/** What contents are shown with: as the file's name says, unless a document's contents are a PDF. */
export async function shownAs(shown: Shown, uri: string): Promise<Shown> {
  if (shown !== "docs") return shown;
  const file = new File(uri).open(FileMode.ReadOnly);
  try {
    return isPdf(await file.readBytes(5)) ? "pdf" : shown;
  } finally {
    file.close();
  }
}

export type Cover = string | VideoThumbnail;
const covers = new Map<string, Promise<Cover | undefined>>();

async function drawCover(file: LibraryFile, version: FileVersion): Promise<Cover | undefined> {
  const named = shownWith(file.name);
  if (
    named !== "docs" &&
    named !== "sheets" &&
    named !== "slides" &&
    named !== "pdf" &&
    named !== "image" &&
    named !== "video"
  ) {
    return undefined;
  }
  const uri = await contentsOf(file, version);
  const shown = await shownAs(named, uri);
  if (shown === "image") return uri;
  if (shown === "video") {
    if (!/\.(mp4|mov|m4v)$/i.test(file.name)) return undefined;
    const player = createVideoPlayer(uri);
    try {
      return (await player.generateThumbnailsAsync([1], { maxWidth: 480 }))[0];
    } finally {
      player.release();
    }
  }
  const picture = pictureFile(`${coverStart}${file.id}-${version.version}-${version.at}`);
  if (picture.exists) return picture.uri;
  if (shown === "pdf") {
    await drawPdfPage(uri, 0, 480, picture.uri);
    return picture.uri;
  }
  if (shown !== "docs" && shown !== "sheets" && shown !== "slides") return undefined;
  const open = await OfficeFile.open(shown, uri, file.name);
  try {
    if (open.kind === "sheets") {
      const book = open as OfficeFile<"sheets">;
      await drawSheet(
        book,
        book.opened.sheets[0]?.index ?? 0,
        { x: 0, y: 0, width: 400, height: 300 },
        1.5,
        picture.uri,
      );
    } else {
      await open.drawPage(0, 480, picture.uri);
    }
  } finally {
    await open.close();
  }
  return picture.uri;
}

/** A small picture of a file's first page. It is drawn once for each version. */
export function useCover(file: LibraryFile): Cover | undefined {
  const version = latest(file);
  const key = `${file.id}-${version.version}-${version.at}`;
  const [cover, setCover] = useState<{ key: string; picture?: Cover }>();
  useEffect(() => {
    let wanted = true;
    if (!covers.has(key)) covers.set(key, drawCover(file, version).catch(() => undefined));
    void covers.get(key)!.then((picture) => wanted && setCover({ key, picture }));
    return () => {
      wanted = false;
    };
    // The key says which contents these are.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return cover?.key === key ? cover.picture : undefined;
}
