import { useEffect, useMemo, useState } from "react";
import { Eye, Megaphone, MessagesSquare } from "lucide-react";
import { useAuth } from "@/features/account";
import { voicePath } from "@/shared/lib/voicePath";
import { voiceActivity } from "@/features/spaces/callsPort";
import { noticesMuted, useMessageNotices } from "@/shared/lib/messageNotices";
import { GENERAL_CHANNEL_KEY } from "@misty/work/spaces/sidebarPrefsTypes";
import type { Space, SpaceConversation } from "@/features/spaces";
import {
  ChannelRowMenu,
  conversationName,
  conversationPath,
  spaceChatPath,
  spacesAPI,
  useSpaceEveryoneMentions,
  useSpaceEveryoneUnread,
  channelLayout,
  ChannelCategoryList,
  useSpacesStore,
  useSpaceConversations,
  turnOnSecondFactor,
  useBlockedBySecondFactor,
  useSpaceThreads,
  useVoicePresence,
  watchVoicePresence,
} from "@/features/spaces";
import {
  CountMark,
  ErrorState,
  IndicatorDot,
  NavGroupHeading,
  NavRow,
  NavRowLabel,
  notify,
  spaceIcons,
} from "@misty-ui/desktop";
import { SidebarTextChannel } from "./SidebarTextChannel";
import { SidebarVoiceRow } from "./SidebarVoiceRow";
import { SpaceCustomSections } from "./SpaceCustomSections";
import { SpaceSidebarDialogs, SpaceSidebarTopRows } from "./SpaceSidebarDialogs";
import { useSpaceSidebarPrefs } from "./useSidebarPrefs";
import { useSpaceChatDraftList } from "@/features/spaces/chat/composer/useSpaceChatDraft";
import { isPrivateAudience } from "@misty/work/spaces/channelAudience";
import { spaceThreadPath } from "@/features/spaces/chat/chatRoute";
import {
  previewRolePermissions,
  usePreviewRoleId,
} from "@/features/spaces/roles/rolePreviewStore";
import { useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import { chatSectionClass, sidebarMarkSlotClass } from "./styles";

const ChannelIcon = spaceIcons.channel;

export function SpaceSections({
  space,
  route,
  open,
}: {
  space: Space;
  route: string;
  open(path: string, event?: React.MouseEvent): void;
}) {
  const { user } = useAuth();
  const { conversations, categories, error, retry, reload } = useSpaceConversations(space.id);
  const sidebarPrefs = useSpaceSidebarPrefs(space.id);
  const [sectionDialog, setSectionDialog] = useState<{
    mode: "create" | "rename";
    id?: string;
    name?: string;
  } | null>(null);
  const needsSecondFactor = useBlockedBySecondFactor(
    space.id,
    Boolean(error) && !conversations.length,
    retry,
  );
  const [browseOpen, setBrowseOpen] = useState(false);
  const [draftsOpen, setDraftsOpen] = useState(false);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [hasOnboarding, setHasOnboarding] = useState(false);
  const activeDrafts = useSpaceChatDraftList(space.id);

  useEffect(() => {
    if (typeof spacesAPI.spaceOnboarding !== "function") return;
    let active = true;
    void spacesAPI
      .spaceOnboarding(space.id)
      .then((res) => {
        if (!active) return;
        const available = res.questions.length > 0 || res.self_assignable_roles.length > 0;
        setHasOnboarding(available);
        if (!res.completed && res.questions.length > 0) {
          setOnboardingOpen(true);
        }
      })
      .catch(() => {
        if (active) setHasOnboarding(false);
      });
    return () => {
      active = false;
    };
  }, [space.id]);
  const [path, query = ""] = route.split("?");
  const inChat = path.includes("/social/misty");
  const openConversation = inChat ? new URLSearchParams(query).get("conversation") : null;
  const notices = useMessageNotices((state) => state.value);
  const hideMuted = sidebarPrefs.prefs.hide_muted;
  const customAssignedIds = useMemo(
    () => new Set(sidebarPrefs.prefs.sections.flatMap((sec) => sec.conversation_ids)),
    [sidebarPrefs.prefs.sections],
  );
  const favoriteSet = useMemo(
    () => new Set(sidebarPrefs.prefs.favorites),
    [sidebarPrefs.prefs.favorites],
  );
  const previewRoleId = usePreviewRoleId(space.id);
  const previewRoles = useSpaceRoles(previewRoleId ? space.id : "");
  const joinedNonDirect = useMemo(
    () =>
      conversations.filter((conversation) => {
        if (isPrivateAudience(conversation)) return false;
        if (conversation.archived_at && conversation.id !== openConversation) return false;
        if (
          conversation.kind !== "voice" &&
          conversation.joined === false &&
          conversation.id !== openConversation
        )
          return false;
        if (previewRoleId && previewRoles) {
          const perms = previewRolePermissions(
            previewRoles,
            previewRoleId,
            conversation.overwrites,
          );
          if (!perms.has("administrator") && !perms.has("messages.read")) return false;
        }
        return true;
      }),
    [conversations, openConversation, previewRoleId, previewRoles],
  );
  const sectionByConvId = useMemo(() => {
    const map = new Map<string, string>();
    for (const sec of sidebarPrefs.prefs.sections) {
      for (const id of sec.conversation_ids) map.set(id, sec.id);
    }
    return map;
  }, [sidebarPrefs.prefs.sections]);
  const isHiddenByMute = (conv: SpaceConversation) =>
    hideMuted &&
    conv.id !== openConversation &&
    noticesMuted(notices, space.id, conv.id, {
      categoryId: conv.category_id,
      sectionId: sectionByConvId.get(conv.id),
    });
  const visibleConversations = useMemo(
    () =>
      joinedNonDirect.filter(
        (conversation) =>
          !customAssignedIds.has(conversation.id) &&
          !favoriteSet.has(conversation.id) &&
          !isHiddenByMute(conversation),
      ),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [
      joinedNonDirect,
      customAssignedIds,
      favoriteSet,
      hideMuted,
      openConversation,
      notices,
      space.id,
    ],
  );
  const hiddenMutedCount = useMemo(
    () => joinedNonDirect.filter((conv) => isHiddenByMute(conv)).length,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [joinedNonDirect, hideMuted, openConversation, notices, space.id],
  );
  const favoriteChannels = useMemo(
    () => joinedNonDirect.filter((conv) => favoriteSet.has(conv.id) && !isHiddenByMute(conv)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [joinedNonDirect, favoriteSet, hideMuted, openConversation, notices, space.id],
  );
  const layout = useMemo(
    () => channelLayout(visibleConversations, categories),
    [visibleConversations, categories],
  );

  const openCreated = (created: SpaceConversation) =>
    open(
      created.kind === "voice"
        ? voicePath(space.id, created.id)
        : conversationPath(space.id, created),
    );
  const everyoneMuted = noticesMuted(notices, space.id, "");
  const everyoneFavorited = favoriteSet.has(GENERAL_CHANNEL_KEY);
  const everyoneCount = useSpaceEveryoneUnread(space.id);
  const everyoneMentionCount = useSpaceEveryoneMentions(space.id);
  const everyoneUnread = everyoneMuted ? 0 : everyoneCount;
  const everyoneMentions = everyoneMuted ? 0 : everyoneMentionCount;
  const everyoneOpen = inChat && !openConversation;
  const markAllRead = async () => {
    try {
      await spacesAPI.markSpaceReadAll(space.id, { includeGeneral: true });
      void reload().catch(() => undefined);
    } catch {
      notify({ message: "Could not mark Space as read.", tone: "error" });
    }
  };
  useEffect(() => watchVoicePresence(space.id), [space.id]);
  const inVoice = useVoicePresence((state) => state.bySpace[space.id]);
  const activeVoice = voiceActivity.get().useActiveVoiceChannel();
  const speaking = voiceActivity.get().useCallSpeaking();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const spaceThreads = useSpaceThreads(space.id);
  const openThreadId = inChat ? new URLSearchParams(query).get("thread") : null;

  const renderChannel = (
    conversation: (typeof conversations)[number],
    threads: typeof spaceThreads,
  ) => {
    if (conversation.kind === "voice") {
      return (
        <SidebarVoiceRow
          key={conversation.id}
          spaceId={space.id}
          path={path}
          conversation={conversation}
          notices={notices}
          activeVoice={activeVoice}
          inVoice={inVoice}
          speaking={speaking}
          members={members}
          open={open}
        />
      );
    }
    const muted = noticesMuted(notices, space.id, conversation.id, {
      categoryId: conversation.category_id,
      sectionId: sectionByConvId.get(conversation.id),
    });
    const unread = muted ? 0 : (conversation.unread_count ?? 0);
    const mentions = muted ? 0 : (conversation.mention_count ?? 0);
    const here = openConversation === conversation.id;
    const row = (
      <NavRow
        key={conversation.id}
        current={here}
        muted={muted}
        className="gap-(--ui-row-gap)"
        onClick={(event) => open(conversationPath(space.id, conversation), event)}
      >
        <span className={sidebarMarkSlotClass}>
          {conversation.kind === "forum" ? (
            <MessagesSquare aria-hidden="true" />
          ) : conversation.is_announcement ? (
            <Megaphone aria-hidden="true" />
          ) : (
            <ChannelIcon aria-hidden="true" />
          )}
        </span>
        <NavRowLabel bright={unread > 0 || here} className="flex-1">
          {conversationName(conversation, user?.id)}
        </NavRowLabel>
        {mentions > 0 ? (
          <CountMark count={mentions} label={`${mentions} mentions`} />
        ) : unread > 0 ? (
          <span className="relative size-2 shrink-0" aria-label={`${unread} unread`}>
            <IndicatorDot />
          </span>
        ) : null}
      </NavRow>
    );
    return (
      <SidebarTextChannel
        key={conversation.id}
        conversationId={conversation.id}
        threads={threads}
        openThread={here ? openThreadId : null}
        row={
          <ChannelRowMenu
            spaceId={space.id}
            conversation={conversation}
            onDeleted={() => (here ? open(spaceChatPath(space.id)) : undefined)}
          >
            {row}
          </ChannelRowMenu>
        }
        onOpenThread={(rootId, event) =>
          open(spaceThreadPath(space.id, conversation.id, rootId), event)
        }
      />
    );
  };

  const conversationRow = (channel: SpaceConversation) => renderChannel(channel, spaceThreads);
  const everyoneMenuRow = (
    <NavRow
      current={everyoneOpen}
      muted={everyoneMuted}
      className="gap-(--ui-row-gap)"
      onClick={(event) => open(spaceChatPath(space.id), event)}
    >
      <span className={sidebarMarkSlotClass}>
        <ChannelIcon aria-hidden="true" />
      </span>
      <NavRowLabel bright={everyoneUnread > 0 || everyoneOpen} className="flex-1">
        {space.general_channel_name || "general"}
      </NavRowLabel>
      {everyoneMentions > 0 ? (
        <CountMark count={everyoneMentions} label={`${everyoneMentions} mentions`} />
      ) : everyoneUnread > 0 ? (
        <span className="relative size-2 shrink-0" aria-label={`${everyoneUnread} unread`}>
          <IndicatorDot />
        </span>
      ) : null}
    </NavRow>
  );

  const everyoneRow = (
    <SidebarTextChannel
      conversationId=""
      threads={spaceThreads}
      openThread={everyoneOpen ? openThreadId : null}
      onOpenThread={(rootId, event) => open(spaceThreadPath(space.id, "", rootId), event)}
      row={<ChannelRowMenu spaceId={space.id}>{everyoneMenuRow}</ChannelRowMenu>}
    />
  );

  const conversationById = useMemo(
    () => new Map(conversations.map((item) => [item.id, item])),
    [conversations],
  );
  if (needsSecondFactor)
    return (
      <ErrorState
        inline
        title={`${space.name} asks for two-factor authentication`}
        line="Turn it on for your account to open this Space."
        action={{
          label: turnOnSecondFactor.label,
          variant: "secondary",
          onClick: turnOnSecondFactor.onSelect,
        }}
      />
    );
  const channelError =
    error && !conversations.length ? (
      <ErrorState
        inline
        title="Channels couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : null;

  if (channelError) return channelError;
  const defaultGroup = layout.categories.find((group) => group.category.default);
  const focusedVoice = conversations.find(
    (c) => c.kind === "voice" && path === voicePath(space.id, c.id),
  );
  const keepShown = [
    openConversation,
    focusedVoice?.id,
    activeVoice?.spaceId === space.id ? activeVoice.channelId : null,
  ];
  const hasFavorites = everyoneFavorited || favoriteChannels.length > 0;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-x-hidden overflow-y-auto px-2 pt-1 pb-4 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
      <SpaceSidebarTopRows
        hideMuted={hideMuted}
        hasOnboarding={hasOnboarding}
        draftCount={activeDrafts.length}
        onBrowse={() => setBrowseOpen(true)}
        onMarkAllRead={() => void markAllRead()}
        onNewSection={() => setSectionDialog({ mode: "create" })}
        onToggleHideMuted={() => void sidebarPrefs.toggleHideMuted()}
        onOpenOnboarding={() => setOnboardingOpen(true)}
        onOpenDrafts={() => setDraftsOpen(true)}
      />
      {hasFavorites ? (
        <section className={chatSectionClass} aria-label="Favorites">
          <NavGroupHeading name="Favorites" />
          {everyoneFavorited ? everyoneRow : null}
          {favoriteChannels.map(conversationRow)}
        </section>
      ) : null}
      <SpaceCustomSections
        spaceId={space.id}
        sections={sidebarPrefs.prefs.sections}
        conversationById={conversationById}
        favoriteSet={favoriteSet}
        isHiddenByMute={isHiddenByMute}
        notices={notices}
        sectionClassName={chatSectionClass}
        reload={reload}
        onToggleCollapsed={(id) => sidebarPrefs.toggleSectionCollapsed(id)}
        onRename={(section) =>
          setSectionDialog({ mode: "rename", id: section.id, name: section.name })
        }
        onDelete={(id) => sidebarPrefs.deleteSection(id)}
        renderConversation={conversationRow}
      />
      {defaultGroup || everyoneFavorited ? null : everyoneRow}
      {layout.loose.map(conversationRow)}
      <ChannelCategoryList
        spaceId={space.id}
        layout={layout}
        keepShown={keepShown}
        className="flex flex-none flex-col gap-3"
        sectionClassName={chatSectionClass}
        slots={(category) =>
          category.id === defaultGroup?.category.id && !everyoneFavorited
            ? { before: everyoneRow, keepBefore: everyoneOpen }
            : {}
        }
        row={conversationRow}
        onCreated={openCreated}
      />
      {hiddenMutedCount > 0 ? (
        <NavRow
          muted
          className="gap-(--ui-row-gap)"
          onClick={() => void sidebarPrefs.toggleHideMuted()}
        >
          <span className={sidebarMarkSlotClass}>
            <Eye aria-hidden="true" />
          </span>
          <NavRowLabel className="flex-1">
            {`Show ${hiddenMutedCount} muted ${hiddenMutedCount === 1 ? "channel" : "channels"}`}
          </NavRowLabel>
        </NavRow>
      ) : null}
      <SpaceSidebarDialogs
        spaceId={space.id}
        generalName={space.general_channel_name || "general"}
        conversations={conversations}
        currentUserId={user?.id}
        browseOpen={browseOpen}
        setBrowseOpen={setBrowseOpen}
        draftsOpen={draftsOpen}
        setDraftsOpen={setDraftsOpen}
        onboardingOpen={onboardingOpen}
        setOnboardingOpen={setOnboardingOpen}
        sectionDialog={sectionDialog}
        setSectionDialog={setSectionDialog}
        onOpenChannel={(channel) => open(conversationPath(space.id, channel))}
        onNavigate={(targetPath) => open(targetPath)}
        onSaveSection={async (mode, name, id) => {
          if (mode === "rename" && id) {
            await sidebarPrefs.renameSection(id, name);
          } else {
            await sidebarPrefs.createSection(name);
          }
        }}
      />
    </div>
  );
}
