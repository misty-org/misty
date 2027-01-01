import { avatarOutline } from "@misty/live/spaces/avatarDecoration";
import { spaceInitials, spaceTone } from "@misty/live/spaces/spaceFace";
import type { Space } from "@misty/live/spaces/spaceTypes";
import { SpaceTile, type SpaceTileProps } from "@misty-ui/mobile";
import { useSpacePicture } from "@/state/peoplePictures";

type Shown = Pick<Space, "id" | "name"> &
  Partial<Pick<Space, "avatar_version" | "avatar_decoration">>;

/** A Space's face: its picture, or its letters on a color that is always its own. */
export function SpaceFace({ space, size }: { space: Shown; size?: SpaceTileProps["size"] }) {
  const picture = useSpacePicture(space.id, space.avatar_version || undefined);
  return (
    <SpaceTile
      initials={spaceInitials(space.name)}
      tone={spaceTone(space.id)}
      picture={picture}
      outline={avatarOutline(space.avatar_decoration)}
      size={size}
    />
  );
}
