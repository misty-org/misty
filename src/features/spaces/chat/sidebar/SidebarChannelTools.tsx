import { BellOff, EyeOff, Pencil, Share2, ShieldCheck, Trash2, UserPlus } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  ConfirmDeleteDialog,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  RowActions,
  RowTools,
  Surface,
  notify,
  useTouch,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { chatMuteId, useMuted } from "@/shared/lib/message_notices";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { channelAudience } from "@/features/spaces/api/channel_audience";
import {
  SpaceDialogs,
  type SpaceDialog,
} from "@/features/spaces/components/space-row/SpaceDialogs";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { useRolesView } from "@/features/spaces/settings/roles_view_store";
import { CreateEditConversationDialog } from "./CreateEditConversationDialog";
import { conversationName } from "./conversation_groups";
import { ShareChannelDialog } from "./ShareChannelDialog";
import { useChannelHover } from "./use_channel_hover";
import { useSpaceConversations } from "./use_space_conversations";

function useChannelRights(spaceId: string) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const owner = space?.role === "owner";
  return {
    space,
    referenceOnly,
    manage: !referenceOnly && (owner || spaceCan(space, "channels.manage")),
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
  const touch = useTouch();
  const { upsert, remove } = useSpaceConversations(props.spaceId);
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [sharing, setSharing] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const conversation = props.conversation;
  const audience = conversation ? channelAudience(conversation) : "space";
  const mine = Boolean(conversation?.permissions?.includes("channels.manage"));
  const canRenameDefault = rights.manage && (!conversation || conversation.is_orchestrator);
  const canEdit =
    Boolean(conversation) &&
    !conversation?.is_orchestrator &&
    !rights.referenceOnly &&
    (audience === "space" ? rights.manage : audience === "single" && mine);
  const canShare =
    !rights.space?.is_personal &&
    Boolean(conversation?.agent_id) &&
    !conversation?.agent_unavailable &&
    audience === "single" &&
    mine &&
    rights.manage;
  const canHide = audience === "direct" && !rights.referenceOnly;
  const canDeleteDirect = audience === "direct" && Boolean(conversation?.left_at);
  const text = conversation?.kind !== "voice";
  const mute = useMuted(
    props.spaceId,
    chatMuteId(props.spaceId, conversation?.id ?? ""),
    "this channel",
  );
  if (!rights.invite && !canEdit && !text) return <>{props.children}</>;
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
      {rights.invite && audience === "space" ? (
        <MenuItem icon={UserPlus} label="Invite people" onSelect={() => setDialog("invite")} />
      ) : null}
      {text ? (
        <MenuCheckItem
          icon={BellOff}
          label="Mute channel"
          checked={mute.muted}
          disabled={mute.bySpace}
          reason="The whole Space is muted"
          closeOnSelect
          onCheckedChange={mute.toggle}
        />
      ) : null}
      {canHide ? <MenuItem icon={EyeOff} label="Close chat" onSelect={() => void hide()} /> : null}
      {canDeleteDirect ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Trash2} label="Delete chat" danger onSelect={() => setDeleting(true)} />
        </>
      ) : null}
      {canShare ? (
        <MenuItem icon={Share2} label="Share with the Space" onSelect={() => setSharing(true)} />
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
          {conversation && audience === "space" && !rights.space?.is_personal ? (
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
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete channel"
            danger
            onSelect={() => setDeleting(true)}
          />
        </>
      ) : null}
    </>
  );
  const showTools = hovered || menuOpen;
  const tools = (
    <RowTools reveal={touch ? (showTools ? "always" : "hover") : "cover"} ground="chrome">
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
        {touch ? (
          <Surface
            tone="sidebar"
            className="absolute inset-y-0 right-0 flex items-center"
            data-reorder-ignore=""
          >
            {tools}
          </Surface>
        ) : (
          tools
        )}
      </div>
      {rights.space ? (
        <SpaceDialogs space={rights.space} open={dialog} onClose={() => setDialog(null)} />
      ) : null}
      {editing && canRenameDefault ? (
        <RenameItemDialog
          key={conversation?.id ?? props.spaceId}
          title="Rename channel"
          initialName={conversation?.title || rights.space?.general_channel_name || "general"}
          onClose={() => setEditing(false)}
          onConfirm={async (title) => {
            if (Array.from(title).length > 80) throw new Error("Use 80 characters or fewer.");
            if (conversation) {
              const saved = await spacesAPI.updateConversation(
                props.spaceId,
                conversation.id,
                title,
              );
              upsert({ ...conversation, title: saved.title, updated_at: saved.updated_at });
            } else {
              const saved = await spacesAPI.renameGeneralChannel(props.spaceId, title);
              useSpacesStore.setState((state) => ({
                spaces: state.spaces.map((space) =>
                  space.id === props.spaceId
                    ? { ...space, general_channel_name: saved.general_channel_name }
                    : space,
                ),
              }));
            }
          }}
        />
      ) : null}
      {conversation && canShare ? (
        <ShareChannelDialog
          spaceId={props.spaceId}
          conversation={conversation}
          open={sharing}
          onOpenChange={setSharing}
          onShared={upsert}
        />
      ) : null}
      {conversation && (canEdit || canDeleteDirect) ? (
        <>
          <CreateEditConversationDialog
            spaceId={props.spaceId}
            open={editing && canEdit}
            onOpenChange={setEditing}
            conversation={conversation}
            onSaved={(saved) => {
              upsert(saved);
              setEditing(false);
            }}
          />
          <ConfirmDeleteDialog
            open={deleting}
            onOpenChange={setDeleting}
            title={canDeleteDirect ? "Delete this chat?" : "Delete this channel?"}
            what={
              canDeleteDirect
                ? `Your chat with ${name} and its messages.`
                : audience === "single"
                  ? `${name} and its messages.`
                  : `${conversation.kind === "text" ? "#" : ""}${name} and its messages, for everyone.`
            }
            onConfirm={async () => {
              try {
                await spacesAPI.deleteOrClearConversation(props.spaceId, conversation.id);
                remove(conversation.id);
                props.onDeleted?.();
              } catch {
                notify({ message: "The channel couldn't be deleted. Try again.", tone: "error" });
              }
            }}
          />
        </>
      ) : null}
    </>
  );
}
