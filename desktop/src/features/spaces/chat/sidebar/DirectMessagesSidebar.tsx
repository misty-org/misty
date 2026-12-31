import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react";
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
} from "@misty-ui/desktop";
import { useAuth } from "@/features/account";

import {
  channelAudience,
  ChannelRowMenu,
  conversationName,
  conversationPath,
  spacesAPI,
  useSpaceConversations,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";
import { noticesMuted, useMessageNotices } from "@/shared/lib/messageNotices";
import { directConversations } from "./directConversations";
import type { ChatPerson } from "./PersonFace";
import { SidebarDirectChannel } from "./SidebarDirectChannel";
import { StartGroup } from "./StartGroup";
import { useGroupPicture } from "./GroupSettingsDialog";
import { useSpaceSidebarPrefs } from "./useSidebarPrefs";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";

import { SpaceSidebarLayout } from "./SpaceSidebarLayout";

import { chatSectionClass, sidebarMarkSlotClass } from "./styles";

export function DirectMessagesSidebar({
  spaceId,
  open,
  route,
}: {
  spaceId: string | null;
  open(path: string): void;
  route: string;
}) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const { conversations, error, retry } = useSpaceConversations(spaceId ?? "");
  const notices = useMessageNotices((state) => state.value);
  const membersBySpace = useSpacesStore((s) => s.membersBySpace);
  const loadMembers = useSpacesStore((s) => s.loadMembers);
  const [expanded, setExpanded] = useState({ direct: true, group: true });
  const [creating, setCreating] = useState(false);

  useEffect(() => {
    if (spaceId && !membersBySpace[spaceId]) {
      void loadMembers(spaceId).catch(() => undefined);
    }
  }, [loadMembers, membersBySpace, spaceId]);

  const people = useMemo<ChatPerson[]>(() => {
    if (!spaceId) return [];
    const byId = new Map<string, ChatPerson>();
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

  const direct = useMemo(() => directConversations(conversations), [conversations]);
  const sidebarPrefs = useSpaceSidebarPrefs(spaceId ?? "");
  const favoriteSet = useMemo(
    () => new Set(sidebarPrefs.prefs.favorites),
    [sidebarPrefs.prefs.favorites],
  );
  const openId = new URLSearchParams(route.split("?")[1] ?? "").get("conversation");
  const shownDirect = useMemo(
    () =>
      sidebarPrefs.prefs.hide_muted && spaceId
        ? direct.filter((dm) => dm.id === openId || !noticesMuted(notices, spaceId, dm.id))
        : direct,
    [direct, sidebarPrefs.prefs.hide_muted, spaceId, openId, notices],
  );
  const favoriteDirect = useMemo(
    () => shownDirect.filter((dm) => favoriteSet.has(dm.id)),
    [shownDirect, favoriteSet],
  );
  const nonFavoriteDirect = useMemo(
    () => shownDirect.filter((dm) => !favoriteSet.has(dm.id)),
    [shownDirect, favoriteSet],
  );
  const sections = (["direct", "group"] as const).map((kind) => ({
    kind,
    items: nonFavoriteDirect.filter((dm) => channelAudience(dm) === kind),
  }));

  const row = (dm: SpaceConversation) => {
    if (!spaceId) return null;
    const muted = noticesMuted(notices, spaceId, dm.id);
    const here = openId === dm.id;
    const onOpen = () => open(conversationPath(spaceId, dm));
    const menu = (content: ReactNode) => (
      <ChannelRowMenu
        spaceId={spaceId}
        conversation={dm}
        onDeleted={() => (here ? open("/chats") : undefined)}
      >
        {content}
      </ChannelRowMenu>
    );
    if (channelAudience(dm) === "direct")
      return (
        <SidebarDirectChannel
          key={dm.id}
          spaceId={spaceId}
          conversation={dm}
          me={me}
          here={here}
          muted={muted}
          menu={menu}
          onOpen={onOpen}
        />
      );
    const unread = muted ? 0 : (dm.unread_count ?? 0);
    return (
      <Fragment key={dm.id}>
        {menu(
          <NavRow current={here} muted={muted} className="gap-(--ui-row-gap)" onClick={onOpen}>
            <span className={sidebarMarkSlotClass}>
              <GroupRowFace spaceId={spaceId} conversation={dm} name={conversationName(dm, me)} />
            </span>
            <NavRowLabel bright={unread > 0 || here} className="min-w-0 flex-1">
              {conversationName(dm, me)}
            </NavRowLabel>
            <CountMark count={unread} label={unread + " unread"} />
          </NavRow>,
        )}
      </Fragment>
    );
  };

  return (
    <SpaceSidebarLayout heading={null} conversationLabel="Direct messages" places={null}>
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          {error && !conversations.length ? (
            <ErrorState
              inline
              title="Messages couldn't load"
              action={{ label: "Try again", onClick: retry }}
            />
          ) : (
            <>
              {favoriteDirect.length > 0 ? (
                <section className={chatSectionClass} aria-label="Pinned">
                  <NavGroupHeading name="Pinned" />
                  {favoriteDirect.map(row)}
                </section>
              ) : null}
              {sections.map(({ kind, items }) => {
                if (!items.length && kind === "group") return null;
                const shown = expanded[kind];
                const label = kind === "direct" ? "Direct messages" : "Groups";
                const unread = items.reduce((n, dm) => n + (dm.unread_count ?? 0), 0);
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
                    {shown && !items.length && (
                      <div className="flex flex-col items-start gap-2 px-2 py-1">
                        <Text size="meta" tone="muted" wrap>
                          {people.length
                            ? "Start a conversation with someone in this Space."
                            : "Invite people to your Space to start a direct message."}
                        </Text>
                        {people.length > 0 && (
                          <Button variant="primary" onClick={() => setCreating(true)}>
                            New message
                          </Button>
                        )}
                      </div>
                    )}
                    {shown && items.map(row)}
                  </section>
                );
              })}
            </>
          )}
        </div>
        {creating && (
          <StartGroup
            key={spaceId}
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

function GroupRowFace({
  spaceId,
  conversation,
  name,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  name: string;
}) {
  const picture = useGroupPicture(spaceId, conversation.id, conversation.avatar_version ?? 0);
  if (picture) {
    return <ChatAvatar id={conversation.id} name={name} size="xs" src={picture} />;
  }
  return <Users aria-hidden="true" />;
}
