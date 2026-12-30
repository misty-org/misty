import { useMemo } from "react";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces";
import { SpaceSwitcher as Picker, useSpacesUnread } from "@/features/spaces/sidebar";
import { shellSwitchSpace } from "@/shell/shell_navigation_port";
export { useSpaceSwitcher } from "@/features/spaces/sidebar";

/** The open Space's switcher. Its menu is the only place that switches Space. */
export function SpaceSwitcher({
  side = "left",
  variant = "rail",
}: {
  side?: "left" | "right";
  variant?: "rail" | "bar";
}) {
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
      variant={variant}
      value={id}
      counts={counts}
      onSelect={(next) => {
        if (next && next !== id) shellSwitchSpace(next);
      }}
    />
  );
}
