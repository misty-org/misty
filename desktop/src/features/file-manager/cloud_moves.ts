import {
  disk,
  sourcesAPI,
  type Conflict,
  type FileEntry,
  type Resolution,
  type SourceStat,
  type SourceTransfer,
  type TransferResult,
} from "@/features/files";
import { invoke } from "@/shared/platform/native_invoke";
import { folderOf, nameOf, type Spot } from "./model";
import { serviceNamed, type StorageService } from "./storage_services";
import { usePlacesStore } from "./use_files_places";

export type Op = "copy" | "move";

/** What is carried: items of one computer or one storage place. */
export interface Load extends Omit<Spot, "path"> {
  paths: string[];
}

export type CloudDirection =
  | SourceTransfer
  | { direction: "between"; source: string; paths: string[]; to: string; folder: string };

/** A name that is taken, and what becomes of the item there when it is replaced. */
export interface TakenName extends Conflict {
  replaced?: string;
}

const placeNamed = (id: string) =>
  usePlacesStore.getState().sourcePlaces?.sources.find((source) => source.id === id);

const serviceOf = (id: string): StorageService | undefined => {
  const origin = placeNamed(id)?.origin;
  return origin?.type === "cloud" ? (origin.service as StorageService) : undefined;
};

/** Services in which "a.txt" and "A.txt" are the same name, as on most Macs and on Windows. */
const FOLDING = new Set<StorageService | undefined>(["dropbox", "onedrive"]);

const keyFor = (into: Spot) => {
  const folds = into.source === undefined || FOLDING.has(serviceOf(into.source));
  return (name: string) =>
    folds ? name.normalize("NFC").toLocaleLowerCase("en") : name.normalize("NFC");
};

function entryOf(stat: SourceStat): FileEntry {
  return {
    name: stat.name,
    path: stat.path,
    kind: stat.folder ? "folder" : "file",
    size: stat.size,
    modifiedMs: stat.modified,
    createdMs: 0,
    hidden: stat.name.startsWith("."),
  };
}

const replacedIn = (id: string): string => {
  const service = serviceOf(id);
  const spec = service && serviceNamed(service);
  return spec?.keepsTrash
    ? `Replacing it moves it to the ${spec.title} trash.`
    : "Replacing it moves it to a folder named .trash there.";
};

export function directionOf(from: Load, into: Spot): CloudDirection | null {
  const { paths } = from;
  if (from.source !== undefined && into.source !== undefined)
    return {
      direction: "between",
      source: from.source,
      paths,
      to: into.source,
      folder: into.path,
    };
  if (from.source !== undefined && into.device === null)
    return { direction: "download", source: from.source, paths, dir: into.path };
  if (into.source !== undefined && from.device === null)
    return { direction: "upload", source: into.source, folder: into.path, paths };
  return null;
}

/** Why files can't go from the one to the other, when they can't. */
export function noWay(from: Load, into: Spot): string | undefined {
  if (from.source !== undefined && into.device !== null)
    return "Cloud files can't go straight to another computer. Copy them to this computer first.";
  if (into.source !== undefined && from.device !== null)
    return "Files on another computer can't go straight to cloud storage. Copy them to this computer first.";
  return undefined;
}

/** The names already in use where these would land. What is copied beside itself gets a new name. */
export async function takenNames(from: Load, into: Spot): Promise<TakenName[]> {
  const beside = (path: string) =>
    from.source !== undefined &&
    from.source === into.source &&
    folderOf({ device: null, source: from.source, path }) === into.path;
  const landing = from.paths.filter((path) => !beside(path));
  if (!landing.length) return [];
  const there =
    into.source === undefined
      ? ((await disk.list(into.path, true))?.entries ?? [])
      : ((await sourcesAPI.listDir(into.source, into.path)) ?? []).map(entryOf);
  const key = keyFor(into);
  const nameHere = (path: string) =>
    from.source === undefined ? nameOf(path) : path.slice(path.lastIndexOf("/") + 1);
  const named = new Map(there.map((entry) => [key(entry.name), entry]));
  return landing.flatMap((source) => {
    const existing = named.get(key(nameHere(source)));
    if (!existing) return [];
    return [
      {
        source,
        existing,
        ...(into.source === undefined ? {} : { replaced: replacedIn(into.source) }),
      },
    ];
  });
}

/**
 * Runs a copy or a move with cloud storage at one end or both. A name that is taken without an
 * answer leaves a move's item where it is, and gives a copy a name of its own.
 */
export function transferCloud(
  op: Op,
  direction: CloudDirection,
  answers: Record<string, Resolution> | null,
  opId: string,
): Promise<TransferResult> {
  if (op === "copy" && !answers && direction.direction !== "between")
    return sourcesAPI.transfer(direction, opId);
  return invoke<TransferResult>("sources_transfer", {
    direction,
    opId,
    op,
    resolutions: answers ?? (op === "move" ? {} : null),
  });
}

/** How a folder of a storage place is named to the person: its path, or the place's own name. */
export const folderLabel = ({ source, path }: Omit<Spot, "device">) =>
  path || (source === undefined ? path : (placeNamed(source)?.name ?? ""));
