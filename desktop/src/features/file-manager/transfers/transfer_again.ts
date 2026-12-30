import type { ExportFrom, Source } from "@/features/file-access";
import type { Load, Op } from "./cloud_moves";
import type { FileActions } from "@/features/file-manager/file_actions";
import type { Spot } from "@/features/file-manager/model";

/** What it takes to do some work again, once the page that started it is gone. */
export type Again =
  | { kind: "bring"; op: Op; from: Load; into: Spot }
  | { kind: "compress"; paths: string[] }
  /** The whole archive, or only some of what is in it. */
  | { kind: "extract"; path: string; items?: string[] }
  | { kind: "export"; from: ExportFrom; name: string; to: string };

type Stored = Record<string, unknown>;
const isText = (value: unknown): value is string => typeof value === "string";
const isTexts = (value: unknown): value is string[] =>
  Array.isArray(value) && value.length > 0 && value.every(isText);
const partsOf = (value: unknown): Stored =>
  (value && typeof value === "object" ? value : {}) as Stored;

function homeOf({ device, source }: Stored): Omit<Spot, "path"> | null {
  // One kept from when Files reached other computers can't be done again.
  if (isText(device)) return null;
  if (source !== undefined && !isText(source)) return null;
  return source === undefined ? {} : { source };
}

function exportFrom({ kind, path, source }: Stored): ExportFrom | null {
  if (!isText(path)) return null;
  if (kind === "disk") return { kind, path };
  return kind === "place" && isText(source) ? { kind, source, path } : null;
}

/** Reads one that was kept, or nothing when it can't be made out. */
export function readAgain(stored: unknown): Again | undefined {
  const { kind, op, from, into, paths, path, items, name, to } = partsOf(stored);
  if (kind === "bring" && (op === "copy" || op === "move")) {
    const [start, end] = [homeOf(partsOf(from)), homeOf(partsOf(into))];
    const { paths: carried } = partsOf(from);
    const { path: folder } = partsOf(into);
    if (start && end && isTexts(carried) && isText(folder))
      return { kind, op, from: { ...start, paths: carried }, into: { ...end, path: folder } };
  }
  if (kind === "compress" && isTexts(paths)) return { kind, paths };
  if (kind === "extract" && isText(path) && (items === undefined || isTexts(items)))
    return { kind, path, ...(items === undefined ? {} : { items }) };
  if (kind === "export" && isText(name) && isText(to)) {
    const start = exportFrom(partsOf(from));
    if (start) return { kind, from: start, name, to };
  }
  return undefined;
}

export const pathsIn = (again: Again) =>
  again.kind === "bring"
    ? again.from.paths.length
    : again.kind === "compress"
      ? again.paths.length
      : again.kind === "extract"
        ? (again.items?.length ?? 1)
        : 1;

/** Whether the storage places it needs are still there. */
export function canDoAgain(again: Again, sources: Source[]): boolean {
  const needed =
    again.kind === "bring"
      ? [again.from.source, again.into.source]
      : again.kind === "export" && again.from.kind === "place"
        ? [again.from.source]
        : [];
  return needed.every((id) => id === undefined || sources.some((source) => source.id === id));
}

/** Does it from the start, so it asks again about names that are taken by now. */
export function doAgain(again: Again, actions: FileActions): Promise<void> {
  switch (again.kind) {
    case "bring":
      return actions.bring(again.op, again.from, again.into);
    case "compress":
      return actions.compressPaths(again.paths);
    case "extract":
      return again.items
        ? actions.extractSome(again.path, again.items)
        : actions.extractPath(again.path);
    case "export":
      return actions.exportAgain(again.from, again.name, again.to);
  }
}
