import { Office } from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { useOfficeMessages } from "@/desktop/shell/DesktopLayout/office/office_mail";
import { useOffice } from "@/desktop/shell/DesktopLayout/office/use_office";

/** Live Office floor plan rendered inside the idle screensaver, with the owner's username on their desk. */
export function ScreensaverOffice() {
  const { user } = useAuth();
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const office = useOffice(account, scope);
  const messages = useOfficeMessages(office);
  const ownerName = user?.username?.trim() || "You";

  return (
    <Office
      buildings={office.buildings}
      lounge={office.lounge}
      messages={messages}
      ownerName={ownerName}
      ambient
    />
  );
}
