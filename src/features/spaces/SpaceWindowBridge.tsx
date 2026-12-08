import { useEffect } from "react";
import { useSpacesStore } from "@/features/spaces/core";
import { spaceWindow, startProfileWindow, switchSpaceWindow } from "@/features/app-windows";

export function SpaceWindowBridge() {
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  useEffect(() => startProfileWindow(), []);
  useEffect(() => {
    if (!ready) return;
    const current = spaceWindow().spaceId;
    if (current && spaces.some((space) => space.id === current)) return;
    const next = spaces[0]?.id ?? null;
    if (next !== current) switchSpaceWindow(next);
  }, [ready, spaces]);
  return null;
}
