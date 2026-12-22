import { useEffect, useMemo, useState } from "react";
import { Plus, Users } from "lucide-react";
import {
  Button,
  CountMark,
  ErrorState,
  IconButton,
  NavGroupHeading,
  NavRow,
  NavRowLabel,
  RowTools,
  Text,
  notify,
} from "@misty/ui";
import { useAuth } from "@/features/account";

import { conversationPath, spacesAPI, useSpacesStore } from "@/features/spaces";
import {
  directName,
  SocialFace,
  refreshDirectory,
  StartGroup,
  useAccountDirectory,
  type SocialPerson,
} from "@/features/spaces/messages";

import { SpaceSidebarLayout } from "./SpaceSidebarLayout";

import { chatSectionClass, faceSlotClass, sidebarMarkSlotClass } from "./styles";
import { directMessagePath } from "./use_start_conversation";

export function DirectMessagesSidebar({
  spaceId,
  open,
  route,
  windowKey,
}: {
  spaceId: string | null;
  open(path: string): void;
  route: string;
  windowKey?: () => string;
}) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const { conversations, owner, error } = useAccountDirectory(me);
  const membersBySpace = useSpacesStore((s) => s.membersBySpace);
  const loadMembers = useSpacesStore((s) => s.loadMembers);
  const [expanded, setExpanded] = useState({ direct: true, group: true });
  const [creating, setCreating] = useState(false);

  useEffect(() => {
    if (spaceId && !membersBySpace[spaceId]) {
      void loadMembers(spaceId).catch(() => undefined);
    }
  }, [loadMembers, membersBySpace, spaceId]);

  const people = useMemo<SocialPerson[]>(() => {
    if (!spaceId) return [];
    const byId = new Map<string, SocialPerson>();
    const sourceMembers = membersBySpace[spaceId] ?? [];
    for (const member of sourceMembers) {
      if (!member.user_id || member.user_id === me || byId.has(member.user_id)) continue;
      byId.set(member.user_id, {
        user_id: member.user_id,
        username: member.name || member.email || member.user_id,
        avatar_version: member.avatar_version ?? 0,
      });
    }
    return [...byId.values()];
  }, [me, membersBySpace, spaceId]);

  const [spaceBusy, setSpaceBusy] = useState(false);
  const busy = spaceBusy;
  const create = async (ids: string[], title: string, _confirmed: boolean) => {
    if (!spaceId) return;
    if (spaceBusy || !ids.length) return;
    setSpaceBusy(true);
    try {
      const created =
        ids.length === 1
          ? await spacesAPI.createConversation(spaceId, "", {
              audience: "direct",
              userId: ids[0],
            })
          : await spacesAPI.createConversation(spaceId, title, {
              audience: "group",
              participantUserIds: ids,
            });
      setCreating(false);
      open(conversationPath(spaceId, created));
    } catch {
      notify({ message: "Couldn’t start this conversation. Try again.", tone: "error" });
    } finally {
      setSpaceBusy(false);
    }
  };

  const visible = conversations ?? [];
  const sections = (["direct", "group"] as const).map((kind) => ({
    kind,
    items: visible.filter((dm) => dm.kind === kind),
  }));

  return (
    <SpaceSidebarLayout heading={null} conversationLabel="Direct messages" places={null}>
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          {error ? (
            <ErrorState
              inline
              title="Messages couldn't load"
              action={{ label: "Try again", onClick: () => void refreshDirectory() }}
            />
          ) : (
            sections.map(({ kind, items }) => {
              if (!items.length && kind === "group") return null;
              const shown = expanded[kind];
              const label = kind === "direct" ? "Direct messages" : "Groups";
              const unread = items.reduce((n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq), 0);
              return (
                <section key={kind} className={chatSectionClass} aria-label={label}>
                  <NavGroupHeading
                    name={label}
                    className="group/row"
                    collapsible={{
                      open: shown,
                      onToggle: () => setExpanded((v) => ({ ...v, [kind]: !v[kind] })),
                    }}
                  >
                    {!shown && unread > 0 ? (
                      <CountMark count={unread} label={unread + " unread"} />
                    ) : null}
                    <RowTools reveal="always">
                      <IconButton
                        label={kind === "direct" ? "New message" : "New group"}
                        onClick={() => setCreating(true)}
                      >
                        <Plus />
                      </IconButton>
                    </RowTools>
                  </NavGroupHeading>
                  {shown && conversations && !items.length && (
                    <div className="flex flex-col items-start gap-2 px-2 py-1">
                      <Text size="meta" tone="muted" wrap>
                        {people.length
                          ? "Start a conversation with someone in this Space."
                          : "Invite people to your Space to start a direct message."}
                      </Text>
                      {people.length > 0 && (
                        <Button variant="quiet" onClick={() => setCreating(true)}>
                          New message
                        </Button>
                      )}
                    </div>
                  )}
                  {shown &&
                    items.map((dm) => {
                      const path = directMessagePath(dm.id);
                      const here = route.split(/[?#]/)[0] === path;
                      const peer = dm.kind === "direct" && dm.members.find((p) => p.user_id !== me);
                      const dmUnread = Math.max(0, dm.last_seq - dm.read_seq);
                      return (
                        <NavRow
                          key={dm.id}
                          face
                          current={here}
                          className="gap-(--ui-row-gap)"
                          onClick={() => open(path)}
                        >
                          {peer ? (
                            <span className={faceSlotClass}>
                              <SocialFace person={peer} size="xs" />
                            </span>
                          ) : (
                            <span className={sidebarMarkSlotClass}>
                              <Users />
                            </span>
                          )}
                          <NavRowLabel bright={dmUnread > 0 || here} className="min-w-0 flex-1">
                            {directName(dm, me)}
                          </NavRowLabel>
                          <CountMark count={dmUnread} label={dmUnread + " unread"} />
                        </NavRow>
                      );
                    })}
                </section>
              );
            })
          )}
        </div>
        {creating && (
          <StartGroup
            key={owner}
            people={people}
            busy={busy}
            close={() => setCreating(false)}
            create={create}
          />
        )}
      </div>
    </SpaceSidebarLayout>
  );
}
