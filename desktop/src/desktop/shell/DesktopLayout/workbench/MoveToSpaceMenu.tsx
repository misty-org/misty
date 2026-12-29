import { Orbit } from "lucide-react";
import { MenuItem, MenuSubmenu, notify } from "@misty/ui";
import { spaceWindow } from "@/features/app-windows";
import { SpaceAvatar, useSpacesStore } from "@/features/spaces";
import { moveOne } from "./move_workspaces";

/** Puts a workspace in another of the person's Spaces. */
export function MoveToSpaceMenu({ scope, id, name }: { scope: string; id: string; name: string }) {
  const here = spaceWindow().spaceId;
  const others = useSpacesStore((state) => state.spaces).filter((space) => space.id !== here);
  if (!others.length) return null;
  return (
    <MenuSubmenu label="Move to Space" icon={Orbit}>
      {others.map((space) => (
        <MenuItem
          key={space.id}
          icon={
            <SpaceAvatar
              space={space}
              className="size-5 rounded-sm"
              fallbackClassName="text-micro"
            />
          }
          label={space.name}
          onSelect={() => {
            moveOne(scope, id, space.id);
            notify({
              message: `Moved ${name} to ${space.name}`,
              action: here
                ? { label: "Undo", onSelect: () => moveOne(scope, id, here) }
                : undefined,
            });
          }}
        />
      ))}
    </MenuSubmenu>
  );
}
