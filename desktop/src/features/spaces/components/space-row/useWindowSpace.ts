import type { Space } from "@/features/spaces/api/dto/entities";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";

export function useWindowSpace(): Space | undefined {
  const spaces = useSpacesStore((state) => state.spaces);
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  return spaceId ? spaces.find((space) => space.id === spaceId) : undefined;
}
