import type { CSSProperties } from "react";
import { spaceInitials, spaceTone } from "@misty/work/spaces/space_face";
import { spacesAPI } from "@/features/spaces/api/api";
import type { Space } from "@/features/spaces/api/dto/entities";
import { Avatar, AvatarFallback, AvatarImage, cn } from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { seedPicture, useVersionedPicture } from "@/shared/lib/versioned_picture";

export { spaceInitials, spaceTone } from "@misty/work/spaces/space_face";

export function seedSpacePicture(spaceId: string, version: number, url: string) {
  seedPicture(`space:${spaceId}`, version, url);
}

export function useSpacePicture(spaceId: string, version: number) {
  return useVersionedPicture(`space:${spaceId}`, version, (asked) =>
    spacesAPI.spacePicture(spaceId, asked),
  );
}

const toneGradient = (spaceId: string) => {
  const tone = `var(--color-tone-${spaceTone(spaceId)})`;
  return `linear-gradient(140deg, color-mix(in srgb, ${tone} 88%, white), color-mix(in srgb, ${tone} 62%, black))`;
};

/** What a Space's avatar shows, its picture or its gradient, as a CSS `background-image`. */
export function useSpaceTint(
  space: Pick<Space, "id"> & Partial<Pick<Space, "avatar_version">>,
): string {
  const picture = useSpacePicture(space.id, space.avatar_version ?? 0);
  return picture ? `url(${JSON.stringify(picture)})` : toneGradient(space.id);
}

export function SpaceAvatar({
  space,
  className,
  fallbackClassName,
}: {
  space: Pick<Space, "id" | "name"> & Partial<Pick<Space, "avatar_version" | "avatar_decoration">>;
  className?: string;
  fallbackClassName?: string;
}) {
  const picture = useSpacePicture(space.id, space.avatar_version ?? 0);
  const style: CSSProperties = { background: toneGradient(space.id) };
  return (
    <Avatar
      shape="tile"
      edge
      outline={avatarOutline(space.avatar_decoration)}
      className={cn("shrink-0", className)}
      aria-label={`${space.name} picture`}
    >
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback
        className={cn("font-semibold tracking-tight text-white", fallbackClassName)}
        style={style}
      >
        {spaceInitials(space.name)}
      </AvatarFallback>
    </Avatar>
  );
}
