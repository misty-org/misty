import { useMemo } from "react";
import { useSpacesStore } from "@/features/spaces";

/** The owner's Spaces by ID and name, the same list until one of those changes. */
export function useSpaceSummaries(): { id: string; name: string }[] {
  const spaces = useSpacesStore((state) => state.spaces);
  const key = spaces.map((space) => `${space.id}\0${space.name}`).join("\n");
  return useMemo(
    () =>
      key
        ? key.split("\n").map((entry) => {
            const [id = "", name = ""] = entry.split("\0");
            return { id, name };
          })
        : [],
    [key],
  );
}
