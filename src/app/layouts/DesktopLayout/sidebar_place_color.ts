import { spaceTone, useWindowSpace } from "@/features/spaces";

export function useSidebarPlaceColor() {
  const space = useWindowSpace();
  return space ? spaceTone(space.id) : undefined;
}
