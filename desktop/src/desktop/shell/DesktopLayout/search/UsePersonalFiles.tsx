import {
  Clock,
  Download,
  FileText,
  Folder,
  HardDrive,
  House,
  LayoutGrid,
  Monitor,
  Star,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { disk, FileNameIcon, type FileEntry, type Places } from "@/features/file-access";
import { parentOf, type FilesPlace } from "@/features/file-manager/model";
import { showInFiles } from "@/features/file-manager/show_in_files";
import { fieldScore } from "@/features/search";
import { icon } from "./SearchIcons";
import type { SearchHit } from "./search_types";

const GROUP = "On this computer";
/** Its own, as a newer search with the same limit would end the one in Files. */
const MOST = 40;
const WAIT_MS = 160;

interface Found {
  words: string;
  hits: SearchHit[];
}
const NOTHING: Found = { words: "", hits: [] };

type Open = (place: FilesPlace, select?: string[]) => void;

function fileHit(entry: FileEntry, index: number, words: string, open: Open): SearchHit {
  const folder = entry.kind === "folder";
  const parent = parentOf(entry.path);
  return {
    id: `computer:${entry.path}`,
    kind: "files",
    group: GROUP,
    // Its path stays out of what Misty remembers of past searches.
    localOnly: true,
    title: entry.name,
    excerpt: [{ text: parent, marked: false }],
    icon: folder ? icon(Folder) : <FileNameIcon name={entry.name} />,
    updatedAt: entry.modifiedMs ? new Date(entry.modifiedMs).toISOString() : undefined,
    // The index forgives typos that the launcher's own scoring doesn't.
    match: Math.max(fieldScore(words, entry.name), 3 - index * 0.05),
    open: () =>
      folder
        ? open({ kind: "disk", path: entry.path })
        : open({ kind: "disk", path: parent }, [entry.path]),
  };
}

function placeHits(places: Places | null, words: string, open: Open): SearchHit[] {
  const at = (path: string): FilesPlace => ({ kind: "disk", path });
  const folders: [string | undefined, string, LucideIcon][] = [
    [places?.home, "Home", House],
    [places?.desktop, "Desktop", Monitor],
    [places?.documents, "Documents", FileText],
    [places?.downloads, "Downloads", Download],
    [places?.applications, "Applications", LayoutGrid],
    ...(places?.drives ?? []).map((drive): [string, string, LucideIcon] => [
      drive.path,
      drive.name,
      HardDrive,
    ]),
  ];
  const all: [FilesPlace, string, LucideIcon][] = [
    ...folders.flatMap(([path, label, Icon]): [FilesPlace, string, LucideIcon][] =>
      path ? [[at(path), label, Icon]] : [],
    ),
    [{ kind: "recent" }, "Recent files", Clock],
    [{ kind: "starred" }, "Starred files", Star],
    [{ kind: "trash" }, "Trash", Trash2],
  ];
  return all.flatMap(([place, label, Icon]) => {
    const match = fieldScore(words, label);
    return match
      ? {
          id: `computer-place:${place.kind === "disk" ? place.path : place.kind}`,
          kind: "files" as const,
          group: GROUP,
          localOnly: true,
          title: label,
          detail: "Files",
          icon: icon(Icon),
          match,
          open: () => open(place),
        }
      : [];
  });
}

/** The person's own files and Files' places. Nothing is asked for, or shown, until they let Files in. */
export function usePersonalFiles(words: string, openRoute: (route: string) => void) {
  const [found, setFound] = useState(NOTHING);
  const places = useRef<Promise<Places | null>>(undefined);
  const latest = useRef(openRoute);
  latest.current = openRoute;
  useEffect(() => {
    if (!words) return setFound(NOTHING);
    let live = true;
    const open: Open = (place, select) => {
      showInFiles(place, select);
      latest.current("/files");
    };
    const look = async (): Promise<SearchHit[]> => {
      const access = await disk.granted();
      if (!live || (access !== "on" && access !== "system")) return [];
      places.current ??= disk.places().catch(() => null);
      const [known, files] = await Promise.all([
        places.current,
        words.length < 2 ? [] : disk.search(words, null, MOST).catch(() => []),
      ]);
      return [
        ...placeHits(known, words, open),
        ...files.map((entry, index) => fileHit(entry, index, words, open)),
      ];
    };
    const timer = window.setTimeout(() => {
      void look()
        .catch(() => [])
        .then((hits) => live && setFound({ words, hits }));
    }, WAIT_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [words]);
  const current = found.words === words;
  return { hits: current ? found.hits : NOTHING.hits, waiting: Boolean(words) && !current };
}
