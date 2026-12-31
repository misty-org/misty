import { useEffect, useState, type ReactNode } from "react";
import {
  Archive,
  ArchiveRestore,
  ArrowLeft,
  Bell,
  BellOff,
  Check,
  Clock,
  Eye,
  EyeOff,
  Lock,
  LockOpen,
  MoreHorizontal,
  Pencil,
  X,
} from "lucide-react";
import type { SpaceThread } from "@/features/spaces/api/dto/entities";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  Input,
  MenuItem,
  MenuSubmenu,
  notify,
  Pressable,
  Text,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import { useScopedChatPanel } from "@/features/spaces/chat/chatSidePanelStore";

const autoCloseChoices = [
  { hours: 24, label: "24 hours" },
  { hours: 72, label: "3 days" },
  { hours: 168, label: "7 days" },
  { hours: 0, label: "Never" },
] as const;

export function ChatThreadHeader({
  spaceId = "",
  threadId = "",
  thread,
  channelName,
  canRename,
  canManage,
  extraActions,
  onThreadUpdated,
  onBackToList,
  onClose,
}: {
  spaceId?: string;
  threadId?: string;
  thread?: SpaceThread;
  channelName: string;
  canRename?: boolean;
  canManage?: boolean;
  extraActions?: ReactNode;
  onThreadUpdated?: (next: SpaceThread) => void;
  onBackToList?: () => void;
  onClose?: () => void;
}) {
  const storeClose = useScopedChatPanel((panel) => panel.closeThread);
  const currentName = thread?.name || "Thread";
  const [editing, setEditing] = useState(false);
  const [draftName, setDraftName] = useState(currentName);
  useEffect(() => {
    setDraftName(currentName);
    setEditing(false);
  }, [threadId, currentName]);

  const notifyThreadsChanged = () => {
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", {
        detail: {
          spaceId,
          event: { type: "thread.updated", payload: { thread_root_id: threadId } },
        },
      }),
    );
  };

  const commitName = async () => {
    setEditing(false);
    const nextName = draftName.trim();
    if (!nextName || nextName === currentName) {
      setDraftName(currentName);
      return;
    }
    const previous = currentName;
    try {
      const res = await spacesAPI.updateThread(spaceId, threadId, { name: nextName });
      onThreadUpdated?.(res.thread);
      notifyThreadsChanged();
      notify({
        message: `Renamed thread to ${nextName}.`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateThread(spaceId, threadId, { name: previous })
              .then((restored) => {
                onThreadUpdated?.(restored.thread);
                notifyThreadsChanged();
              })
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      setDraftName(previous);
      notify({
        message: error instanceof Error ? error.message : "Could not rename this thread.",
        tone: "error",
      });
    }
  };

  const toggleFollow = async () => {
    const nextFollowing = !(thread?.following ?? true);
    const previous = thread;
    if (thread) onThreadUpdated?.({ ...thread, following: nextFollowing });
    try {
      await spacesAPI.setThreadFollow(spaceId, threadId, nextFollowing);
      notifyThreadsChanged();
      notify({
        message: nextFollowing ? "Following this thread." : "Left this thread.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .setThreadFollow(spaceId, threadId, !nextFollowing)
              .then(() => {
                if (previous) onThreadUpdated?.(previous);
                notifyThreadsChanged();
              })
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      if (previous) onThreadUpdated?.(previous);
      notify({
        message: error instanceof Error ? error.message : "Could not update thread membership.",
        tone: "error",
      });
    }
  };

  const toggleMute = async () => {
    const nextMuted = !(thread?.muted ?? false);
    const previous = thread;
    if (thread) onThreadUpdated?.({ ...thread, muted: nextMuted });
    try {
      await spacesAPI.setThreadMute(spaceId, threadId, nextMuted);
      notifyThreadsChanged();
      notify({
        message: nextMuted ? "Muted this thread." : "Unmuted this thread.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .setThreadMute(spaceId, threadId, !nextMuted)
              .then(() => {
                if (previous) onThreadUpdated?.(previous);
                notifyThreadsChanged();
              })
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      if (previous) onThreadUpdated?.(previous);
      notify({
        message: error instanceof Error ? error.message : "Could not update mute setting.",
        tone: "error",
      });
    }
  };

  const setState = async (nextState: "open" | "closed" | "locked") => {
    const previousState = thread?.state ?? "open";
    try {
      const res = await spacesAPI.updateThread(spaceId, threadId, { state: nextState });
      onThreadUpdated?.(res.thread);
      notifyThreadsChanged();
      notify({
        message:
          nextState === "locked"
            ? "Thread locked."
            : nextState === "closed"
              ? "Thread closed."
              : "Thread reopened.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateThread(spaceId, threadId, { state: previousState })
              .then((restored) => {
                onThreadUpdated?.(restored.thread);
                notifyThreadsChanged();
              })
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update thread state.",
        tone: "error",
      });
    }
  };

  const setAutoClose = async (hours: number) => {
    const previousHours = thread?.auto_close_hours ?? 168;
    try {
      const res = await spacesAPI.updateThread(spaceId, threadId, { auto_close_hours: hours });
      onThreadUpdated?.(res.thread);
      const chosen = autoCloseChoices.find((item) => item.hours === hours)?.label ?? `${hours}h`;
      notify({
        message:
          hours === 0
            ? "Thread will stay open until closed manually."
            : `Thread will close after ${chosen} of inactivity.`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateThread(spaceId, threadId, { auto_close_hours: previousHours })
              .then((restored) => onThreadUpdated?.(restored.thread))
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not change auto-close timing.",
        tone: "error",
      });
    }
  };

  const threadState = thread?.state ?? "open";
  const following = thread?.following ?? true;
  const muted = thread?.muted ?? false;
  const autoCloseHours = thread?.auto_close_hours ?? 168;

  return (
    <FramedBar
      start={
        <div className="flex min-w-0 flex-1 items-center gap-1.5">
          {onBackToList ? (
            <IconButton label="All threads" onClick={onBackToList}>
              <ArrowLeft />
            </IconButton>
          ) : null}
          {thread?.is_private ? <Lock className="shrink-0" aria-hidden="true" /> : null}
          {editing && canRename ? (
            <Input
              value={draftName}
              onChange={(event) => setDraftName(event.target.value)}
              onBlur={() => void commitName()}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void commitName();
                } else if (event.key === "Escape") {
                  event.preventDefault();
                  setDraftName(currentName);
                  setEditing(false);
                }
              }}
              maxLength={120}
              aria-label="Thread name"
              autoFocus
              className="min-w-0 flex-1"
            />
          ) : canRename ? (
            <Pressable
              onClick={() => setEditing(true)}
              aria-label="Rename thread"
              className="min-w-0 shrink rounded-sm px-1 py-0.5 text-left hover:bg-row-hover"
            >
              <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0">
                {currentName}
              </Text>
            </Pressable>
          ) : (
            <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0 shrink">
              {currentName}
            </Text>
          )}
          <Text size="meta" tone="muted" className="min-w-0 shrink">
            {channelName}
          </Text>
        </div>
      }
    >
      {extraActions}
      <IconButton
        label={muted ? "Unmute thread" : "Mute thread"}
        aria-pressed={muted}
        onClick={() => void toggleMute()}
      >
        {muted ? <BellOff /> : <Bell />}
      </IconButton>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Thread options">
            <MoreHorizontal />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <MenuItem
            icon={following ? EyeOff : Eye}
            label={following ? "Leave thread" : "Follow thread"}
            onSelect={() => void toggleFollow()}
          />
          <MenuItem
            icon={muted ? Bell : BellOff}
            label={muted ? "Unmute thread" : "Mute thread"}
            onSelect={() => void toggleMute()}
          />
          {canRename ? (
            <>
              <DropdownMenuSeparator />
              <MenuItem icon={Pencil} label="Rename thread" onSelect={() => setEditing(true)} />
              {threadState === "open" ? (
                <MenuItem
                  icon={Archive}
                  label="Close thread"
                  onSelect={() => void setState("closed")}
                />
              ) : threadState === "closed" || canManage ? (
                <MenuItem
                  icon={ArchiveRestore}
                  label="Reopen thread"
                  onSelect={() => void setState("open")}
                />
              ) : null}
              {canManage ? (
                <MenuItem
                  icon={threadState === "locked" ? LockOpen : Lock}
                  label={threadState === "locked" ? "Unlock thread" : "Lock thread"}
                  onSelect={() => void setState(threadState === "locked" ? "open" : "locked")}
                />
              ) : null}
              <MenuSubmenu icon={Clock} label="Auto-close after">
                {autoCloseChoices.map((choice) => (
                  <MenuItem
                    key={choice.hours}
                    icon={autoCloseHours === choice.hours ? Check : undefined}
                    label={choice.label}
                    onSelect={() => void setAutoClose(choice.hours)}
                  />
                ))}
              </MenuSubmenu>
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      <IconButton label="Close thread" onClick={onClose ?? storeClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}
