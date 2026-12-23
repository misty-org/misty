import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";
import type { Step } from "./file_words";

/** Folders on a computer that are kept at hand in Work, by the place they are in. */
type Store = { pins: Record<string, Step[]> };

export const usePins = create<Store>()(persist((): Store => ({ pins: {} }), { name: "pinned_folders", storage: keptOnPhone<Store>() }));

const change = (placeId: string, next: (pins: Step[]) => Step[]) =>
  usePins.setState(({ pins }) => {
    const { [placeId]: old = [], ...others } = pins;
    const now = next(old);
    return { pins: now.length ? { ...others, [placeId]: now } : others };
  });

export const unpin = (placeId: string, path: string) => change(placeId, (pins) => pins.filter((pin) => pin.path !== path));

/** Whether a folder is pinned, and a way to pin it or let it go. */
export function usePin(placeId: string, { path, name }: Step) {
  const pinned = usePins(({ pins }) => pins[placeId]?.some((pin) => pin.path === path) ?? false);
  return { pinned, toggle: () => (pinned ? unpin(placeId, path) : change(placeId, (pins) => [...pins.filter((pin) => pin.path !== path), { path, name }])) };
}

/** Keeps the pins of a folder that was renamed from this phone, and of the folders in it. */
export function followPins(placeId: string, from: Step, to: Step) {
  if (!usePins.getState().pins[placeId]) return;
  change(placeId, (pins) =>
    pins.map((pin) => {
      if (pin.path === from.path) return { path: to.path, name: to.name };
      const rest = pin.path.slice(from.path.length);
      return pin.path.startsWith(from.path) && /^[\\/]/.test(rest) ? { ...pin, path: to.path + rest } : pin;
    }),
  );
}

/** Forgets the pins in the places this is true for. */
export const forgetPins = (gone: (placeId: string) => boolean) =>
  usePins.setState(({ pins }) => ({ pins: Object.fromEntries(Object.entries(pins).filter(([id]) => !gone(id))) }));
