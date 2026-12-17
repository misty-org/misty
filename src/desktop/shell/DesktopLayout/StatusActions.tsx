import { useContext } from "react";
import { Bell, PanelsTopLeft, SquareTerminal } from "lucide-react";
import { Button, IconButton } from "@misty/ui";
import { useModeTerminalTabs } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import {
  useSpaceConversationList,
  useSpaceEveryoneUnread,
  useWindowSpace,
} from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import { BottomBarModeContext, useBottomBarOpen } from "./bottom_bar_open_context";
import { localPagePath, navigationKey, useNavigationOwner } from "./shell_modes";
import { revealDestination } from "./use_shell_navigation";

export function TerminalStatus() {
  const navigation = useContext(BottomBarModeContext);
  if (!navigation) return null;
  return (
    <TerminalToggle
      terminal={navigation.mode === "terminal"}
      toggle={() =>
        navigation.switchMode(navigation.mode === "terminal" ? "workbench" : "terminal")
      }
    />
  );
}

function TerminalToggle({ terminal, toggle }: { terminal: boolean; toggle(): void }) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const { tabs } = useModeTerminalTabs(navigationKey(account, profile, windowId, id));
  const action = terminal ? "Return to Studio" : "Switch to Shell";
  const Icon = terminal ? PanelsTopLeft : SquareTerminal;
  return tabs.length ? (
    <Button
      variant="quiet"
      icon={Icon}
      onClick={toggle}
      aria-label={`${action}, ${tabs.length} local terminal tabs`}
    >
      {tabs.length}
    </Button>
  ) : (
    <IconButton label={action} onClick={toggle}>
      <Icon />
    </IconButton>
  );
}

export function useShellUnread() {
  const { account } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const sharedId = id && space?.id === id && !space.is_personal ? id : "";
  const { data } = useSpaceConversationList(sharedId);
  const general = useSpaceEveryoneUnread(sharedId);
  const notices = useMessageNotices((state) => state.value);
  const { conversations, friends } = useAccountDirectory(account);
  if (id && space?.id !== id) return 0;
  if (sharedId) {
    const generalUnread = noticesMuted(notices, sharedId, "") ? 0 : general;
    return (data ?? []).reduce(
      (total, c) =>
        c.archived_at ||
        c.readable === false ||
        c.kind === "voice" ||
        noticesMuted(notices, sharedId, c.id)
          ? total
          : total + Math.max(0, c.unread_count ?? 0),
      generalUnread,
    );
  }
  return (conversations ?? []).reduce(
    (n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq),
    friends?.incoming?.length ?? 0,
  );
}

export function ActivityStatus() {
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const open = useBottomBarOpen();
  const count = useShellUnread();
  if (id && space?.id !== id) return null;
  const show = () => revealDestination(localPagePath(id, "activity"), open);
  return count ? (
    <Button
      onClick={show}
      variant="quiet"
      icon={Bell}
      aria-label={`Open activity, ${count} unread`}
    >
      {count}
    </Button>
  ) : (
    <IconButton label="Open activity" onClick={show}>
      <Bell />
    </IconButton>
  );
}
