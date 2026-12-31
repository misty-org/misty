import { portraitOf, portraits } from "@misty/work/people/portraits";
import { Avatar, type AvatarProps } from "@misty-ui/mobile";

/** A person's face: their picture, or the drawn face that is theirs until they have one. */
export function PersonAvatar({
  portrait,
  ...props
}: Omit<AvatarProps, "art"> & { /** The one a Space gave them. */ portrait?: number }) {
  return (
    <Avatar
      {...props}
      art={props.picture ? undefined : portraits[portraitOf(props.id, portrait)]}
    />
  );
}
