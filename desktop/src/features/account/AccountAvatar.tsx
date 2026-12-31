import {
  useAccountAvatarUrl,
  useAuth,
  useNativeSessionStore,
  useUserStore,
} from "@/features/account";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { avatarColorClass, avatarInkClass } from "@/shared/lib/avatarPalette";
import { Avatar, AvatarFallback, AvatarImage, cn, type AvatarSize } from "@misty-ui/desktop";
import { useShallow } from "zustand/react/shallow";
import { emailName, initialsForProfile } from "./accountMenuText";

export function useAccountFace(portraitSlot?: number | null) {
  const currentUser = useNativeSessionStore((state) => state.status?.currentUser ?? null);
  const { user } = useAuth();
  const me = useUserStore(
    useShallow((state) => ({
      id: state.me?.id,
      email: state.me?.email,
      username: state.me?.username,
      avatarVersion: state.me?.avatar_version ?? 0,
      outline: avatarOutline(state.me?.avatar_decoration),
    })),
  );
  const account = user ?? currentUser;
  const accountMe = me.id === account?.id ? me : null;
  const email = accountMe?.email ?? account?.email ?? "";
  const displayName = accountMe?.username ?? account?.username ?? emailName(email) ?? "Misty";
  const initials = initialsForProfile(displayName, email);
  const avatarVersion = accountMe?.avatarVersion ?? user?.avatarVersion ?? 0;
  const avatarUrl = useAccountAvatarUrl(account?.id, avatarVersion, portraitSlot);
  const outline = accountMe ? accountMe.outline : user?.avatarDecoration?.outline;
  return {
    accountId: account?.id,
    signedIn: Boolean(account),
    displayName,
    initials,
    avatarUrl,
    outline,
  };
}

export function AccountAvatar(props: {
  size?: AvatarSize;
  portraitSlot?: number | null;
  shape?: "circle" | "tile";
  className?: string;
}) {
  const face = useAccountFace(props.portraitSlot);
  return (
    <Avatar
      shape={props.shape ?? "tile"}
      size={props.size}
      outline={face.outline}
      className={cn("shrink-0", props.className)}
    >
      {face.avatarUrl ? (
        <AvatarImage src={face.avatarUrl} alt={`${face.displayName} profile picture`} />
      ) : null}
      <AvatarFallback
        className={
          face.accountId ? cn(avatarColorClass(face.accountId), avatarInkClass) : undefined
        }
      >
        {face.initials}
      </AvatarFallback>
    </Avatar>
  );
}
