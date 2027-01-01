import { AccountAvatar, useAccountFace } from "@features/account";
import { Button, PresenceFace, type MemberPresence } from "@misty-ui/desktop";
import { UserCircle } from "lucide-react";
import { forwardRef, memo, type ButtonHTMLAttributes } from "react";

/** As wide as its face, in the rail's own control size. */
const faceButtonClass = "group/profile size-(--ui-control-size) rounded-full p-0";

export const AccountNavButton = memo(
  forwardRef<
    HTMLButtonElement,
    Omit<ButtonHTMLAttributes<HTMLButtonElement>, "className"> & {
      open: boolean;
      presence: MemberPresence;
    }
  >(function AccountNavButton({ open, presence, ...buttonProps }, ref) {
    const face = useAccountFace();
    return (
      <Button
        ref={ref}
        className={faceButtonClass}
        fill
        variant="quiet"
        type="button"
        data-avatar-button=""
        aria-label="Account"
        aria-haspopup="menu"
        aria-expanded={open}
        {...buttonProps}
      >
        {face.signedIn ? (
          <PresenceFace presence={presence} face="sm">
            <AccountAvatar size="sm" />
          </PresenceFace>
        ) : (
          <UserCircle className="shrink-0 transition-colors" />
        )}
      </Button>
    );
  }),
);
