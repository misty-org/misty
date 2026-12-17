import { useState } from "react";
import { Plus, Users } from "lucide-react";
import {
  Button,
  ErrorState,
  Text,
  CountMark,
  IconButton,
  NavGroupHeading,
  NavRow,
  NavRowLabel,
  RowTools,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import type { WorkspaceView } from "@/features/app-windows";
import {
  FriendFace,
  refreshDirectory,
  StartGroup,
  directName,
  useAccountDirectory,
} from "@/features/spaces/messages";
import { ConversationFilter, NoConversations, useConversationFilter } from "./ConversationFilter";
import { openSidebarRoute } from "./space_navigation";
import { chatSectionClass, faceSlotClass, sidebarMarkSlotClass } from "./styles";
import { directMessagePath, useStartConversation } from "./use_start_conversation";

type Props = { route: string; onOpen(view: WorkspaceView): void };

export function PersonalPlaces({ route, onOpen }: Props) {
  const { user } = useAuth();
  const { friends } = useAccountDirectory(user?.id ?? "");
  const path = route.split(/[?#]/)[0];
  const here = path === "/home/friends" || path === "/home";
  return (
    <NavRow
      current={here}
      className="gap-(--ui-row-gap) font-medium"
      onClick={(event) => openSidebarRoute("/home/friends", onOpen, event)}
    >
      <span className={sidebarMarkSlotClass}>
        <Users aria-hidden="true" />
      </span>
      <NavRowLabel bright={here} className="flex-1">
        Friends
      </NavRowLabel>
      <CountMark count={friends?.incoming.length ?? 0} label="Friend requests" />
    </NavRow>
  );
}

export function PersonalMessages({ route, onOpen }: Props) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const { friends, conversations, owner, error } = useAccountDirectory(me);
  const filter = useConversationFilter();
  const [expanded, setExpanded] = useState({ direct: true, group: true });
  const [creating, setCreating] = useState(false);
  const open = (path: string, event?: React.MouseEvent) => openSidebarRoute(path, onOpen, event);
  const { busy, create } = useStartConversation(owner, (path) => {
    setCreating(false);
    setExpanded({ direct: true, group: true });
    filter.reset();
    open(path);
  });
  const compose = (event: React.MouseEvent) =>
    friends?.friends.length ? setCreating(true) : open("/home/friends", event);
  const visible =
    conversations?.filter((dm) =>
      filter.match(
        dm.last_seq - dm.read_seq,
        directName(dm, me),
        ...dm.members.filter((m) => m.user_id !== me).map((m) => m.username),
      ),
    ) ?? [];
  const sections = (["direct", "group"] as const).map((kind) => ({
    kind,
    items: visible.filter((dm) => dm.kind === kind),
  }));
  const first = sections[0]?.items[0] ?? sections[1]?.items[0];
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ConversationFilter
        label="Search people and groups"
        filter={filter}
        openFirst={first ? () => open(directMessagePath(first.id)) : undefined}
      />
      <div className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
        {error ? (
          <ErrorState
            inline
            title="Messages couldn't load"
            action={{ label: "Try again", onClick: () => void refreshDirectory() }}
          />
        ) : conversations && !visible.length && filter.active ? (
          <NoConversations filter={filter} />
        ) : (
          sections.map(({ kind, items }) => {
            if (!items.length && (kind === "group" || filter.active)) return null;
            const shown = filter.active || expanded[kind];
            const label = kind === "direct" ? "Direct messages" : "Groups";
            const unread = items.reduce((n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq), 0);
            return (
              <section key={kind} className={chatSectionClass} aria-label={label}>
                <NavGroupHeading
                  name={label}
                  className="group/row"
                  collapsible={
                    filter.active
                      ? undefined
                      : {
                          open: shown,
                          onToggle: () => setExpanded((v) => ({ ...v, [kind]: !v[kind] })),
                        }
                  }
                >
                  {!shown && unread > 0 ? (
                    <CountMark count={unread} label={unread + " unread"} />
                  ) : null}
                  <RowTools reveal="always">
                    <IconButton
                      label={kind === "direct" ? "New message" : "New group"}
                      onClick={compose}
                    >
                      <Plus />
                    </IconButton>
                  </RowTools>
                </NavGroupHeading>
                {shown && conversations && !items.length && (
                  <div className="flex flex-col items-start gap-2 px-2 py-1">
                    <Text size="meta" tone="muted" wrap>
                      {friends?.friends.length
                        ? "Choose a friend or start a group."
                        : "Add a friend to start a chat."}
                    </Text>
                    <Button variant="quiet" onClick={compose}>
                      {friends?.friends.length ? "New conversation" : "Find friends"}
                    </Button>
                  </div>
                )}
                {shown &&
                  items.map((dm) => {
                    const path = directMessagePath(dm.id);
                    const here = route.split(/[?#]/)[0] === path;
                    const peer = dm.kind === "direct" && dm.members.find((p) => p.user_id !== me);
                    const unread = Math.max(0, dm.last_seq - dm.read_seq);
                    return (
                      <NavRow
                        key={dm.id}
                        face
                        current={here}
                        className="gap-(--ui-row-gap)"
                        onClick={(event) => open(path, event)}
                      >
                        {peer ? (
                          <span className={faceSlotClass}>
                            <FriendFace person={peer} size="xs" />
                          </span>
                        ) : (
                          <span className={sidebarMarkSlotClass}>
                            <Users />
                          </span>
                        )}
                        <NavRowLabel bright={unread > 0 || here} className="min-w-0 flex-1">
                          {directName(dm, me)}
                        </NavRowLabel>
                        <CountMark count={unread} label={unread + " unread"} />
                      </NavRow>
                    );
                  })}
              </section>
            );
          })
        )}
      </div>
      {creating && friends && (
        <StartGroup
          key={owner}
          friends={friends.friends}
          busy={busy}
          close={() => setCreating(false)}
          create={create}
        />
      )}
    </div>
  );
}
