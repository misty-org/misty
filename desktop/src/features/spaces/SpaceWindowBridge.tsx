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
    const target = spaces.find((space) => space.is_personal)?.id ?? null;
    if (target !== current) switchSpaceWindow(target);
  }, [ready, spaces]);
  return null;
}
