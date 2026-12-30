import { Eye, Users } from "lucide-react";
import { NavGroupHeading, NavList, NavRow, NavRowLabel, Text } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import type { useWindowSpace } from "@/features/spaces";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import type { useSharedRows } from "./shared/SharedRows";
import {
  SpaceIncomingTransfersBanner,
  type useIncomingSpaceTransfers,
} from "./shared/SharedTransferBanner";
import { sharedWorkspacePath } from "./shared/shared_route";
import type { useSharedBuildChats } from "./shared/shared_build_chat_store";

/** The chats other people let this person read or work in. */
export function SharedWithMeChats({
  chats,
  activeId,
  onOpen,
}: {
  chats: ReturnType<typeof useSharedBuildChats>["chats"];
  activeId?: string;
  onOpen(sessionId: string): void;
}) {
  return (
    <section aria-label="Shared with me" className="flex flex-col pt-2">
      <NavGroupHeading
        name="Shared with me"
        count={chats.length}
        className="px-(--ui-row-inset) opacity-70"
      />
      <NavList>
        {chats.map((chat) => {
          const current = activeId === chat.session_id;
          return (
            <NavRow
              key={chat.session_id}
              hover="fill"
              current={current}
              className="min-w-0 justify-start"
              onClick={() => onOpen(chat.session_id)}
            >
              {chat.level === "work" ? <Users aria-hidden="true" /> : <Eye aria-hidden="true" />}
              <NavRowLabel bright={current} className="min-w-0 flex-1">
                {chat.title}
              </NavRowLabel>
              <Text size="caption" tone="muted" className="shrink-0">
                {chat.handed ? `From ${chat.owner_name}` : chat.owner_name}
              </Text>
            </NavRow>
          );
        })}
      </NavList>
    </section>
  );
}

/** The Space's shared workspaces, and the ones someone wants to hand over. */
export function SharedWorkspaceRows({
  account,
  space,
  rows,
  transfers,
  onReload,
  onOpen,
}: {
  account: string;
  space: ReturnType<typeof useWindowSpace>;
  rows: ReturnType<typeof useSharedRows>["rows"];
  transfers: ReturnType<typeof useIncomingSpaceTransfers>["transfers"];
  onReload: ReturnType<typeof useIncomingSpaceTransfers>["reload"];
  onOpen(view: WorkspaceView): void;
}) {
  return (
    <section aria-label="Shared" className="flex flex-col pt-2">
      <NavGroupHeading
        name="Shared"
        count={rows.length + transfers.length}
        className="px-(--ui-row-inset) opacity-70"
      />
      <SpaceIncomingTransfersBanner
        compact
        space={space}
        userId={account}
        transfers={transfers}
        onReload={onReload}
        onAccepted={(workspace) =>
          openWorkPage(sharedWorkspacePath(workspace.space_id, workspace.id), onOpen)
        }
      />
      {rows.length > 0 ? (
        <NavList>
          {rows.map((row) => (
            <NavRow
              key={row.id}
              hover="fill"
              current={row.current}
              className="min-w-0 justify-start"
              onClick={row.onOpen}
            >
              {row.icon ? <span className="flex shrink-0">{row.icon}</span> : null}
              <NavRowLabel bright={row.current} className="min-w-0 flex-1">
                {row.title}
              </NavRowLabel>
              {row.trailingBadge}
            </NavRow>
          ))}
        </NavList>
      ) : null}
    </section>
  );
}
