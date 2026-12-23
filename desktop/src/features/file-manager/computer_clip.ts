import { disk } from "@/features/files";
import type { Load } from "./cloud_moves";

/**
 * What was copied on another computer or in cloud storage. The system's clipboard only holds
 * files of this computer.
 */
export interface HeldClip {
  loads: Load[];
  cut: boolean;
}

let held: { clip: HeldClip; over: Promise<string> } | null = null;

const onSystem = () =>
  disk.clipboard().then(
    (files) => JSON.stringify([files?.paths ?? [], files?.stamp ?? 0]),
    () => "",
  );

/** Holds these for the next paste, until something is copied on this computer. */
export function holdClip(loads: Load[], cut: boolean) {
  held = { clip: { loads, cut }, over: onSystem() };
}

export const dropClip = () => {
  held = null;
};

/** The held files, unless something else was copied on this computer since. */
export async function heldClip(): Promise<HeldClip | null> {
  const now = held;
  if (!now) return null;
  if ((await onSystem()) === (await now.over)) return now.clip;
  if (held === now) held = null;
  return null;
}
