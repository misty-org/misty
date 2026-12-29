import { useMemo } from "react";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore, useSpaceTint } from "@/features/spaces";
import {
  SpaceSwitcher as Picker,
  useSpacesUnread,
  type SpaceFolder,
} from "@/features/spaces/sidebar";
import { shellSwitchSpace } from "@/shell/shell_navigation_port";
export { useSpaceSwitcher } from "@/features/spaces/sidebar";

/** The colors of the open Space's picture, for the tray under it. */
export function useOpenSpaceTint(): string | undefined {
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === id));
  const tint = useSpaceTint(space ?? { id: "" });
  return space && tint;
}

/** The open Space's picture at the top of the rail, the folder of its pages. Its menu is the only place that
 * switches Space. */
export function SpaceSwitcher({ side, folder }: { side: "left" | "right"; folder?: SpaceFolder }) {
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const spaces = useSpacesStore((state) => state.spaces);
  const invitations = useSpacesStore((state) => state.invitations.length);
  const others = useMemo(
    () => spaces.map((space) => space.id).filter((space) => space !== id),
    [spaces, id],
  );
  const unread = useSpacesUnread(others);
  const counts = {
    bySpace: new Map([...unread].map(([space, count]) => [space, { count }])),
    total: [...unread.values()].reduce((sum, count) => sum + count, invitations),
  };
  return (
    <Picker
      side={side}
      value={id}
      counts={counts}
      folder={folder}
      onSelect={(next) => {
        if (next && next !== id) shellSwitchSpace(next);
      }}
    />
  );
}
