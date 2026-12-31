import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { createUiMemory, notify, reorderIds } from "@misty-ui/desktop";
import {
  disk,
  sourcesAPI,
  type Source,
  type SourcePlaces,
  type Volume,
} from "@/features/file-access";
import { pickPaths } from "@/shared/lib/filePick";
import { messageOf } from "@/features/file-manager/format";
import { localPath, type FileItem } from "@/features/file-manager/model";

/** A pinned folder is a location on this computer: a shortcut to it, with a name of its own. */
export type Pin = Source & { origin: { type: "local"; path: string; volume?: string } };

const isPin = (source: Source): source is Pin => source.origin.type === "local";

const orderMemory = createUiMemory<string[]>({
  scope: "files-pins",
  normalize: (stored) =>
    Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : undefined,
});
const ORDER = "order";

/** In the order the person gave them, then those never moved, in the order they were pinned. */
export function orderPins(pins: Pin[], order: readonly string[]): Pin[] {
  const placed = order.flatMap((id) => pins.find((pin) => pin.id === id) ?? []);
  return [...placed, ...pins.filter((pin) => !order.includes(pin.id))];
}

export function usePins(places: SourcePlaces | null): Pin[] {
  const order = orderMemory.useEntry(ORDER);
  const sources = places?.sources;
  return useMemo(() => orderPins((sources ?? []).filter(isPin), order ?? []), [sources, order]);
}

export function movePin(pins: Pin[], id: string, target: string, after: boolean) {
  orderMemory.set(
    ORDER,
    reorderIds(
      pins.map((pin) => pin.id),
      [id],
      target,
      after,
    ),
  );
}

export function stepPin(pins: Pin[], id: string, direction: -1 | 1) {
  const target = pins[pins.findIndex((pin) => pin.id === id) + direction];
  if (target) movePin(pins, id, target.id, direction === 1);
}

export function pinOf(path: string | undefined, places: SourcePlaces | null): Pin | undefined {
  if (!path) return undefined;
  return places?.sources.filter(isPin).find((pin) => pin.origin.path === path);
}

export async function pinFolders(paths: string[]) {
  for (const path of paths) {
    try {
      await sourcesAPI.addFolder(path, false);
    } catch (cause) {
      notify({ message: messageOf(cause, "That folder couldn't be pinned."), tone: "error" });
    }
  }
}

export async function pickPin() {
  try {
    await pinFolders(await pickPaths({ folders: true, multiple: true, title: "Pin a folder" }));
  } catch (cause) {
    notify({ message: messageOf(cause, "The folder picker couldn't open."), tone: "error" });
  }
}

/** The folders a drag would pin: none when it holds anything else, or only folders pinned before. */
export function pinnable(items: FileItem[], places: SourcePlaces | null): string[] {
  const paths = items.map((item) =>
    item.folder && item.source.kind === "disk" ? localPath(item) : undefined,
  );
  if (!paths.every((path): path is string => Boolean(path))) return [];
  return paths.filter((path) => !pinOf(path, places));
}

/** The pin the person is asked about before it goes. */
export const useUnpinning = create<{ pin: Pin | null }>(() => ({ pin: null }));

export const askUnpin = (pin: Pin | null) => useUnpinning.setState({ pin });

export type PinState = "Not found" | "Not connected";

const isGone = (cause: unknown) => messageOf(cause, "").includes("isn't there anymore");

const connected = (pin: Pin, volumes: Volume[]) =>
  !pin.origin.volume || volumes.some((volume) => volume.fingerprint === pin.origin.volume);

/**
 * Which pinned folders aren't there now, by id. A place says it is lost only once something read
 * it, so each folder is looked at when the places change and when the person goes somewhere else.
 */
export function useGonePins(pins: Pin[], volumes: Volume[] | undefined, at: unknown) {
  const [gone, setGone] = useState<Record<string, PinState>>({});
  useEffect(() => {
    let live = true;
    void Promise.all(
      pins.map((pin) =>
        disk.info(pin.origin.path).then(
          () => [],
          (cause: unknown) => {
            if (!isGone(cause)) return [];
            const state: PinState = connected(pin, volumes ?? []) ? "Not found" : "Not connected";
            return [[pin.id, state] as const];
          },
        ),
      ),
    ).then((found) => live && setGone(Object.fromEntries(found.flat())));
    return () => {
      live = false;
    };
  }, [pins, volumes, at]);
  return gone;
}
