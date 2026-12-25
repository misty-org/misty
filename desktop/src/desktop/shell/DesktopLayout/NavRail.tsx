import { AccountAvatar, useAccountFace } from "@/features/account";
import {
  Button,
  PresenceFace,
  Text,
  cn,
  type MemberPresence,
  type PresenceFaceSize,
} from "@misty/ui";
import { UserCircle } from "lucide-react";
import { forwardRef, memo, type ButtonHTMLAttributes } from "react";
import { useSpacesStore, useWindowSpace } from "@/features/spaces";
import { profileDockClass } from "./styles";

export { AccountAvatar };

export const AccountNavButton = memo(
  forwardRef<
    HTMLButtonElement,
    Omit<ButtonHTMLAttributes<HTMLButtonElement>, "className"> & {
      open: boolean;
      className?: string;
      avatarClassName?: string;
      label?: string | null;
      showAccountName?: boolean;
      presence?: MemberPresence;
      faceSize?: PresenceFaceSize;
      line?: string;
    }
  >(function AccountNavButton(
    {
      open,
      className,
      avatarClassName,
      label,
      showAccountName,
      presence,
      faceSize = "sm",
      line,
      ...buttonProps
    },
    ref,
  ) {
    const props = { open, className, avatarClassName, label, showAccountName, presence, line };
    const face = useAccountFace();
    const space = useWindowSpace();
    const slot = useSpacesStore((state) =>
      space
        ? state.membersBySpace[space.id]?.find((m) => m.user_id === face.accountId)?.portrait_slot
        : undefined,
    );
    const avatar = props.presence ? (
      <AccountAvatar portraitSlot={slot} size={faceSize} shape="circle" />
    ) : (
      <AccountAvatar className={props.avatarClassName} />
    );
    const name = props.label ?? (props.showAccountName ? face.displayName : null);

    return (
      <Button
        ref={ref}
        className={cn("group/profile", props.className ?? profileDockClass)}
        fill
        variant="quiet"
        type="button"
        aria-label="Account"
        aria-haspopup="menu"
        aria-expanded={props.open}
        {...buttonProps}
      >
        {face.signedIn ? (
          props.presence ? (
            <PresenceFace presence={props.presence} face={faceSize}>
              {avatar}
            </PresenceFace>
          ) : (
            avatar
          )
        ) : (
          <UserCircle className="shrink-0 transition-colors" />
        )}
        {name ? (
          <span className="flex min-w-0 flex-1 flex-col text-left">
            <Text tone="default">{name}</Text>
            {props.line ? (
              <Text size="caption" tone="muted">
                {props.line}
              </Text>
            ) : null}
          </span>
        ) : null}
      </Button>
    );
  }),
);
