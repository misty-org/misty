import { create } from "zustand";

export interface BackgroundUpdate {
  updating: boolean;
  error: string | null;
}

export const useBackgroundUpdates = create<Record<string, BackgroundUpdate>>(() => ({}));

const errorText = (reason: unknown) =>
  (reason as { code?: string } | null)?.code === "conflict"
    ? "it has changes of its own"
    : reason instanceof Error
      ? reason.message
      : String(reason || "It didn't finish.");

export async function inBackground(
  key: string,
  work: () => Promise<unknown>,
): Promise<{ ok: true } | { ok: false; reason: unknown } | null> {
  if (useBackgroundUpdates.getState()[key]?.updating) return null;
  useBackgroundUpdates.setState({ [key]: { updating: true, error: null } });
  try {
    await work();
    useBackgroundUpdates.setState((items) => {
      const next = { ...items };
      delete next[key];
      return next;
    }, true);
    return { ok: true };
  } catch (reason) {
    useBackgroundUpdates.setState({ [key]: { updating: false, error: errorText(reason) } });
    return { ok: false, reason };
  }
}

export function clearBackgroundUpdate(key: string) {
  if (!useBackgroundUpdates.getState()[key]) return;
  useBackgroundUpdates.setState((items) => {
    const next = { ...items };
    delete next[key];
    return next;
  }, true);
}
