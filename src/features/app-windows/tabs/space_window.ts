import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openingSpaceKey } from "@/features/app-windows/profiles/profile_window";

const noSpaceKey = "none";
const legacyPersonalKey = "personal";

export interface SpaceWindowIdentity {
  key: string;
  spaceId: string | null;
}

function validKey(key: unknown): key is string {
  return typeof key === "string" && /^[A-Za-z0-9_-]{1,100}$/.test(key);
}

function identityFor(key: string | null): SpaceWindowIdentity {
  if (!validKey(key) || key === noSpaceKey || key === legacyPersonalKey)
    return { key: noSpaceKey, spaceId: null };
  return { key, spaceId: key };
}

export const isLegacyPersonalSide = (side: unknown) => side === legacyPersonalKey;

export const useSpaceWindowStore = create<{ identity: SpaceWindowIdentity }>(() => ({
  identity: identityFor(openingSpaceKey()),
}));

export function spaceForNewItems(): string | null {
  return useSpaceWindowStore.getState().identity.spaceId;
}

const listeners = new Set<(next: SpaceWindowIdentity, previous: SpaceWindowIdentity) => void>();

export function spaceWindow(): SpaceWindowIdentity {
  return useSpaceWindowStore.getState().identity;
}

export function onSpaceWindowSwitch(
  listener: (next: SpaceWindowIdentity, previous: SpaceWindowIdentity) => void,
): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function followSpaceWindow(key: string | null) {
  const previous = spaceWindow();
  const identity = identityFor(key);
  if (previous.key === identity.key) return;
  useSpaceWindowStore.setState({ identity });
  for (const listener of listeners) listener(identity, previous);
}

export function switchSpaceWindow(spaceId: string | null) {
  followSpaceWindow(spaceId);
  if (!hasTauriInternals()) return;
  const { spaceId: space } = spaceWindow();
  void invoke("profile_window_set_space", { space }).catch(() => undefined);
}
