import {
  Archive,
  ArchiveRestore,
  Bell,
  BellOff,
  CheckCheck,
  Copy,
  EyeOff,
  Folder,
  FolderPlus,
  LogOut,
  Pencil,
  Pin,
  ShieldCheck,
  Star,
  Trash2,
  UserPlus,
  Users,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  RowActions,
  RowTools,
  notify,
} from "@misty-ui/desktop";
import { GENERAL_CHANNEL_KEY } from "@misty/work/spaces/sidebarPrefsTypes";
import { useAuth } from "@/features/account";
import {
  MUTE_DURATIONS,
  channelNoticeKey,
  chatMuteId,
  setTargetNoticeLevel,
  useMessageNotices,
  useMuted,
} from "@/shared/lib/messageNotices";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { channelAudience } from "@misty/work/spaces/channelAudience";
import type { SpaceDialog } from "@/features/spaces/components/space-row/SpaceDialogs";
import {
  markSpaceChatReadLocally,
  reloadSpaceConversations,
} from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { useRolesView } from "@/features/spaces/settings/rolesViewStore";
import { ChannelMenuDialogs } from "./ChannelMenuDialogs";
import { conversationName } from "./conversationGroups";
import { useChannelHover } from "./useChannelHover";
import { useSpaceSidebarPrefs } from "./useSidebarPrefs";
import { useSpaceConversations } from "./useSpaceConversations";

function useChannelRights(spaceId: string) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const owner = space?.role === "owner";
  return {
    space,
    referenceOnly,
    manage: !referenceOnly && (owner || spaceCan(space, "channels.manage")),
    archive:
      !referenceOnly &&
      (owner || spaceCan(space, "channels.manage") || spaceCan(space, "channels.archive")),
    invite: !referenceOnly && Boolean(space) && spaceCan(space, "space.invite"),
    write: !referenceOnly,
  };
}

export function ChannelRowMenu(props: {
  spaceId: string;
  conversation?: SpaceConversation;
  onDeleted?(): void;
  children: ReactNode;
  threadAction?: ReactNode;
}) {
  const { user } = useAuth();
  const rights = useChannelRights(props.spaceId);
  const { hovered, events } = useChannelHover();
  const { upsert, remove } = useSpaceConversations(props.spaceId);
  const sidebarPrefs = useSpaceSidebarPrefs(props.spaceId);
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const [editing, setEditing] = useState(false);
  const [addingPeople, setAddingPeople] = useState(false);
  const [groupSettingsOpen, setGroupSettingsOpen] = useState(false);
  const [creatingSection, setCreatingSection] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const conversation = props.conversation;
  const favKey = conversation?.id ?? GENERAL_CHANNEL_KEY;
  const isFavorited = sidebarPrefs.prefs.favorites.includes(favKey);
  const currentSection = conversation
    ? sidebarPrefs.prefs.sections.find((sec) => sec.conversation_ids.includes(conversation.id))
    : undefined;
  const audience = conversation ? channelAudience(conversation) : "space";
  const canRenameDefault = rights.manage && !conversation;
  const canEdit =
    Boolean(conversation) && !rights.referenceOnly && audience === "space" && rights.manage;
  const canHide = audience === "direct" && !rights.referenceOnly;
  const canDeleteDirect = audience === "direct" && Boolean(conversation?.left_at);
  const isGroup = Boolean(conversation) && audience === "group" && !rights.referenceOnly;
  const isDirectOrGroup = audience === "direct" || audience === "group";
  const text = conversation?.kind !== "voice";
  const canAddPeople =
    Boolean(conversation) &&
    !rights.referenceOnly &&
    audience === "space" &&
    text &&
    (rights.manage || Boolean(conversation?.permissions?.includes("messages.write")));
  const canLeaveChannel =
    Boolean(conversation) &&
    !rights.referenceOnly &&
    audience === "space" &&
    text &&
    conversation?.joined !== false;
  const canArchive =
    Boolean(conversation) && !rights.referenceOnly && audience === "space" && rights.archive;
  const isArchived = Boolean(conversation?.archived_at);
  const toggleArchive = async () => {
    if (!conversation) return;
    const next = !isArchived;
    try {
      const updated = await spacesAPI.archiveConversation(props.spaceId, conversation.id, next);
      upsert(updated);
      if (next) props.onDeleted?.();
      notify({
        message: next ? `Archived #${conversation.title}.` : `Unarchived #${conversation.title}.`,
        action: {
          label: "Undo",
          onSelect: () =>
            void spacesAPI
              .archiveConversation(props.spaceId, conversation.id, !next)
              .then((restored) => upsert(restored))
              .catch(() => undefined),
        },
      });
    } catch {
      notify({ message: "Could not update channel archive state.", tone: "error" });
    }
  };
  const duplicate = async () => {
    if (!conversation) return;
    try {
      const copy = await spacesAPI.duplicateConversation(props.spaceId, conversation.id);
      upsert(copy);
      notify({ message: `Duplicated as #${copy.title}.` });
    } catch {
      notify({ message: "Could not duplicate this channel.", tone: "error" });
    }
  };
  const channelKey = channelNoticeKey(props.spaceId, conversation?.id ?? "");
  const channelLevel = useMessageNotices(
    (state) => state.value.overrides?.[channelKey]?.level ?? "default",
  );
  const mute = useMuted(
    props.spaceId,
    chatMuteId(props.spaceId, conversation?.id ?? ""),
    "this channel",
  );
  if (!rights.invite && !canEdit && !text && !canLeaveChannel && !isGroup)
    return <>{props.children}</>;
  const markRead = async () => {
    try {
      if (conversation) {
        await spacesAPI.markConversationRead(props.spaceId, conversation.id, 0);
        markSpaceChatReadLocally(props.spaceId, conversation.id);
      } else {
        await spacesAPI.markRead(props.spaceId, 0);
        markSpaceChatReadLocally(props.spaceId, "");
      }
      void reloadSpaceConversations(props.spaceId).catch(() => undefined);
    } catch {
      notify({ message: "Could not mark channel as read.", tone: "error" });
    }
  };
  const leaveChannel = async () => {
    if (!conversation) return;
    try {
      await spacesAPI.leaveConversation(props.spaceId, conversation.id);
      upsert({ ...conversation, joined: false, unread_count: 0 });
      props.onDeleted?.();
      notify({
        message: `Left #${conversation.title}.`,
        action: {
          label: "Undo",
          onSelect: () =>
            void spacesAPI
              .joinConversation(props.spaceId, conversation.id)
              .then((rejoined) => upsert(rejoined))
              .catch(() => undefined),
        },
      });
    } catch {
      notify({ message: "Could not leave this channel. Try again.", tone: "error" });
    }
  };
  const leaveGroup = async () => {
    if (!conversation) return;
    try {
      await spacesAPI.leaveConversation(props.spaceId, conversation.id);
      remove(conversation.id);
      props.onDeleted?.();
      notify({ message: `Left ${name}.` });
    } catch {
      notify({ message: "Could not leave this group. Try again.", tone: "error" });
    }
  };
  const hide = async () => {
    if (!conversation) return;
    try {
      await spacesAPI.hideConversation(props.spaceId, conversation.id);
      remove(conversation.id);
      props.onDeleted?.();
    } catch {
      notify({ message: "The chat couldn't be closed. Try again.", tone: "error" });
    }
  };
  const name = conversation ? conversationName(conversation, user?.id) : "";
  const actions = () => (
    <>
      {text && !rights.referenceOnly ? (
        <MenuItem icon={CheckCheck} label="Mark as read" onSelect={() => void markRead()} />
      ) : null}
      {!rights.referenceOnly ? (
        <MenuCheckItem
          icon={isDirectOrGroup ? Pin : Star}
          label={isDirectOrGroup ? "Pin to top" : "Favorite"}
          checked={isFavorited}
          closeOnSelect
          onCheckedChange={() => void sidebarPrefs.toggleFavorite(favKey)}
        />
      ) : null}
      {isGroup ? (
        <MenuItem icon={Users} label="Group settings" onSelect={() => setGroupSettingsOpen(true)} />
      ) : null}
      {conversation && !rights.referenceOnly && !isDirectOrGroup ? (
        <MenuSubmenu icon={Folder} label="Move to section">
          {sidebarPrefs.prefs.sections.map((section) => (
            <MenuCheckItem
              key={section.id}
              label={section.name}
              checked={currentSection?.id === section.id}
              closeOnSelect
              onCheckedChange={() =>
                void sidebarPrefs.moveConversationToSection(
                  conversation.id,
                  currentSection?.id === section.id ? null : section.id,
                )
              }
            />
          ))}
          {currentSection ? (
            <MenuItem
              label="Default category"
              onSelect={() => void sidebarPrefs.moveConversationToSection(conversation.id, null)}
            />
          ) : null}
          {sidebarPrefs.prefs.sections.length > 0 ? <MenuSeparator /> : null}
          <MenuItem
            icon={FolderPlus}
            label="New section"
            onSelect={() => setCreatingSection(true)}
          />
        </MenuSubmenu>
      ) : null}
      {canAddPeople ? (
        <MenuItem icon={UserPlus} label="Add people" onSelect={() => setAddingPeople(true)} />
      ) : null}
      {rights.invite && audience === "space" ? (
        <MenuItem icon={UserPlus} label="Invite people" onSelect={() => setDialog("invite")} />
      ) : null}
      {text ? (
        <>
          <MenuSubmenu icon={Bell} label="Notifications">
            {(
              [
                { value: "default", label: "Use Space default" },
                { value: "all", label: "All messages" },
                { value: "mentions", label: "Mentions only" },
                { value: "off", label: "Nothing" },
              ] as const
            ).map((option) => (
              <MenuCheckItem
                key={option.value}
                label={option.label}
                checked={channelLevel === option.value}
                closeOnSelect
                onCheckedChange={() =>
                  setTargetNoticeLevel(channelKey, option.value, name ? `#${name}` : "this channel")
                }
              />
            ))}
          </MenuSubmenu>
          <MenuCheckItem
            icon={BellOff}
            label="Mute channel"
            checked={mute.muted}
            disabled={mute.bySpace}
            reason="The whole Space is muted"
            closeOnSelect
            onCheckedChange={mute.toggle}
          />
          {!mute.muted && !mute.bySpace ? (
            <MenuSubmenu icon={BellOff} label="Mute for…">
              {MUTE_DURATIONS.map((dur) => (
                <MenuItem
                  key={dur.label}
                  label={`For ${dur.label}`}
                  onSelect={() => mute.muteFor(dur.ms, dur.label)}
                />
              ))}
              <MenuSeparator />
              <MenuItem label="Until I turn it back on" onSelect={() => mute.muteFor()} />
            </MenuSubmenu>
          ) : null}
        </>
      ) : null}
      {canLeaveChannel ? (
        <MenuItem icon={LogOut} label="Leave channel" onSelect={() => void leaveChannel()} />
      ) : null}
      {isGroup ? (
        <MenuItem icon={LogOut} label="Leave group" danger onSelect={() => void leaveGroup()} />
      ) : null}
      {canHide ? <MenuItem icon={EyeOff} label="Close chat" onSelect={() => void hide()} /> : null}
      {canDeleteDirect ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Trash2} label="Delete chat" danger onSelect={() => setDeleting(true)} />
        </>
      ) : null}
      {canRenameDefault ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Pencil} label="Rename channel" onSelect={() => setEditing(true)} />
        </>
      ) : null}
      {canEdit ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Pencil} label="Edit channel" onSelect={() => setEditing(true)} />
          <MenuItem icon={Copy} label="Duplicate channel" onSelect={() => void duplicate()} />
          {conversation && audience === "space" ? (
            <MenuItem
              icon={ShieldCheck}
              label="Channel access"
              onSelect={() => {
                useRolesView
                  .getState()
                  .show(props.spaceId, { kind: "channel", id: conversation.id });
                setDialog("roles");
              }}
            />
          ) : null}
          {canArchive ? (
            <MenuItem
              icon={isArchived ? ArchiveRestore : Archive}
              label={isArchived ? "Unarchive channel" : "Archive channel"}
              onSelect={() => void toggleArchive()}
            />
          ) : null}
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete channel"
            danger
            onSelect={() => setDeleting(true)}
          />
        </>
      ) : canArchive ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={isArchived ? ArchiveRestore : Archive}
            label={isArchived ? "Unarchive channel" : "Archive channel"}
            onSelect={() => void toggleArchive()}
          />
        </>
      ) : null}
    </>
  );
  const showTools = hovered || menuOpen;
  const tools = (
    <RowTools reveal="cover" ground="chrome">
      {props.threadAction}
      <RowActions
        label="Channel actions"
        onOpenChange={setMenuOpen}
        className={showTools ? "opacity-100" : undefined}
      >
        {actions}
      </RowActions>
    </RowTools>
  );
  return (
    <>
      <div {...events} className="group/row relative flex flex-col">
        <ContextMenu>
          <ContextMenuTrigger asChild>{props.children}</ContextMenuTrigger>
          <ContextMenuContent>{actions()}</ContextMenuContent>
        </ContextMenu>
        {tools}
      </div>
      <ChannelMenuDialogs
        spaceId={props.spaceId}
        space={rights.space}
        conversation={conversation}
        name={name}
        dialog={dialog}
        setDialog={setDialog}
        editing={editing}
        setEditing={setEditing}
        deleting={deleting}
        setDeleting={setDeleting}
        addingPeople={addingPeople}
        setAddingPeople={setAddingPeople}
        groupSettingsOpen={groupSettingsOpen}
        setGroupSettingsOpen={setGroupSettingsOpen}
        creatingSection={creatingSection}
        setCreatingSection={setCreatingSection}
        canRenameDefault={canRenameDefault}
        canAddPeople={canAddPeople}
        isGroup={isGroup}
        canEdit={canEdit}
        canDeleteDirect={canDeleteDirect}
        sidebarPrefs={sidebarPrefs}
        upsert={upsert}
        remove={remove}
        onDeleted={props.onDeleted}
      />
    </>
  );
}
