import { useState, type ReactNode } from "react";
import { BellOff, EyeOff, SlidersHorizontal, Share2, ShieldCheck, Trash2 } from "lucide-react";
import {
  ConfirmDeleteDialog,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  RowActions,
  SwipeRow,
  notify,
  useStack,
  type SwipeAction,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  channelAudience,
  conversationName,
  spaceCan,
  spacesAPI,
  useSpaceConversations,
  useSpacesStore,
  type Space,
  type SpaceConversation,
} from "@/features/spaces";
import { chatMuteId, useMuted } from "@/shared/lib/message_notices";
import { MobileChannelDialog } from "./MobileChannelDialog";
import { ShareSingleChannelDialog } from "./SpaceDialogs";
import { pushSpaceSettingsSection } from "./SpaceSettingsScreen";

export function ChannelRowContainer({
  space,
  conversation,
  children,
}: {
  space: Space;
  conversation: SpaceConversation;
  children: ReactNode;
}) {
  const stack = useStack();
  const { user } = useAuth();
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const { upsert, remove } = useSpaceConversations(space.id);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [sharing, setSharing] = useState(false);

  const audience = channelAudience(conversation);
  const canManage =
    !referenceOnly && (space.role === "owner" || spaceCan(space, "channels.manage"));
  const mine = Boolean(conversation.permissions?.includes("channels.manage"));
  const canEdit =
    !conversation.is_orchestrator &&
    !referenceOnly &&
    (audience === "space" ? canManage : audience === "single" && mine);
  const canShare =
    Boolean(conversation.agent_id) &&
    !conversation.agent_unavailable &&
    audience === "single" &&
    mine &&
    canManage;
  const canHide = audience === "direct" && !referenceOnly;
  const canDeleteDirect = audience === "direct" && Boolean(conversation.left_at);
  const isText = conversation.kind !== "voice";
  const mute = useMuted(space.id, chatMuteId(space.id, conversation.id), "this channel");
  const name = conversationName(conversation, user?.id);

  const hide = async () => {
    try {
      await spacesAPI.hideConversation(space.id, conversation.id);
      remove(conversation.id);
    } catch {
      notify({ message: "The chat couldn’t be closed. Try again.", tone: "error" });
    }
  };

  const trailing: SwipeAction[] = [];
  if (isText && !mute.bySpace) {
    trailing.push({
      id: "mute",
      label: mute.muted ? "Unmute" : "Mute",
      icon: BellOff,
      onSelect: () => mute.toggle(),
    });
  }
  if (canHide) {
    trailing.push({
      id: "close",
      label: "Close",
      icon: EyeOff,
      onSelect: () => void hide(),
    });
  }
  if (canEdit || canDeleteDirect) {
    trailing.push({
      id: "delete",
      label: "Delete",
      icon: Trash2,
      tone: "danger",
      onSelect: () => setDeleting(true),
    });
  }

  const hasActions = isText || canHide || canDeleteDirect || canShare || canEdit;

  return (
    <>
      <SwipeRow trailing={trailing} disabled={!trailing.length}>
        <div className="group/row relative">
          {children}
          {hasActions ? (
            <RowActions label={`${name} actions`}>
              {() => (
                <>
                  {isText ? (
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
                  {canHide ? (
                    <MenuItem icon={EyeOff} label="Close chat" onSelect={() => void hide()} />
                  ) : null}
                  {canDeleteDirect ? (
                    <>
                      <MenuSeparator />
                      <MenuItem
                        icon={Trash2}
                        label="Delete chat"
                        danger
                        onSelect={() => setDeleting(true)}
                      />
                    </>
                  ) : null}
                  {canShare ? (
                    <MenuItem
                      icon={Share2}
                      label="Share with the Space"
                      onSelect={() => setSharing(true)}
                    />
                  ) : null}
                  {canEdit ? (
                    <>
                      <MenuSeparator />
                      <MenuItem
                        icon={SlidersHorizontal}
                        label="Edit channel"
                        onSelect={() => setEditing(true)}
                      />
                      {audience === "space" ? (
                        <MenuItem
                          icon={ShieldCheck}
                          label="Channel access"
                          onSelect={() =>
                            pushSpaceSettingsSection(stack, space, {
                              kind: "channel",
                              channelId: conversation.id,
                            })
                          }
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
              )}
            </RowActions>
          ) : null}
        </div>
      </SwipeRow>

      {canEdit ? (
        <MobileChannelDialog
          spaceId={space.id}
          open={editing}
          onOpenChange={setEditing}
          conversation={conversation}
          onSaved={(saved) => {
            upsert(saved);
            setEditing(false);
          }}
        />
      ) : null}

      {canShare ? (
        <ShareSingleChannelDialog
          spaceId={space.id}
          conversation={conversation}
          open={sharing}
          onOpenChange={setSharing}
          onShared={upsert}
        />
      ) : null}

      {canEdit || canDeleteDirect ? (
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
              await spacesAPI.deleteOrClearConversation(space.id, conversation.id);
              remove(conversation.id);
            } catch {
              notify({ message: "The channel couldn’t be deleted. Try again.", tone: "error" });
            }
          }}
        />
      ) : null}
    </>
  );
}
