import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import { Archive, Lock, MessagesSquare, Plus, X } from "lucide-react";
import {
  Badge,
  Button,
  CountMark,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  Field,
  FramedBar,
  IconButton,
  Input,
  PaneLoading,
  Pressable,
  SearchField,
  Segment,
  SegmentTrack,
  Surface,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceEvent, SpaceMember, SpaceThread } from "@/features/spaces/api/dto/entities";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spacesResync";
import { spansToText } from "./messageText";
import { ChatAvatar } from "./ChatAvatar";

const shortDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const shortTime = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

function formatThreadTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const now = new Date();
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();
  return sameDay ? shortTime.format(date) : shortDate.format(date);
}

export function ChatThreadsListHeader({
  canCreate,
  onNewThread,
  onClose,
}: {
  canCreate: boolean;
  onNewThread: () => void;
  onClose: () => void;
}) {
  return (
    <FramedBar
      start={
        <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0 flex-1">
          Threads
        </Text>
      }
    >
      {canCreate ? (
        <Button type="button" variant="secondary" icon={Plus} onClick={onNewThread}>
          New thread
        </Button>
      ) : null}
      <IconButton label="Close threads" onClick={onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

export function ChatThreadsListPanel({
  spaceId,
  conversationId,
  channelName,
  members,
  currentUserId,
  canCreatePrivate,
  createOpen,
  onCreateOpenChange,
  onOpenThread,
}: {
  spaceId: string;
  conversationId: string;
  channelName: string;
  members: SpaceMember[];
  currentUserId?: string;
  canCreatePrivate: boolean;
  createOpen: boolean;
  onCreateOpenChange: (open: boolean) => void;
  onOpenThread: (thread: SpaceThread) => void;
}) {
  const [threads, setThreads] = useState<SpaceThread[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [filter, setFilter] = useState<"open" | "closed">("open");
  const [query, setQuery] = useState("");
  const [newName, setNewName] = useState("");
  const [newMessage, setNewMessage] = useState("");
  const [newPrivate, setNewPrivate] = useState(false);
  const [pickedMembers, setPickedMembers] = useState<string[]>([]);
  const [creating, setCreating] = useState(false);

  const load = useCallback(async () => {
    setError("");
    try {
      const res = await spacesAPI.channelThreads(spaceId, conversationId, true);
      setThreads(res.threads ?? []);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load threads.");
    } finally {
      setLoading(false);
    }
  }, [spaceId, conversationId]);

  useEffect(() => {
    setLoading(true);
    void load();
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ spaceId?: string; event?: SpaceEvent }>).detail;
      if (detail?.spaceId && detail.spaceId !== spaceId) return;
      void load();
    };
    window.addEventListener("misty:space-message-event", onEvent);
    window.addEventListener(spaceReadEvent, onEvent);
    window.addEventListener(spacesResyncEvent, onEvent);
    return () => {
      window.removeEventListener("misty:space-message-event", onEvent);
      window.removeEventListener(spaceReadEvent, onEvent);
      window.removeEventListener(spacesResyncEvent, onEvent);
    };
  }, [load, spaceId]);

  const openThreads = useMemo(
    () => threads.filter((t) => (t.state ?? "open") === "open"),
    [threads],
  );
  const closedThreads = useMemo(
    () => threads.filter((t) => t.state === "closed" || t.state === "locked"),
    [threads],
  );
  const shown = useMemo(() => {
    const list = filter === "open" ? openThreads : closedThreads;
    const needle = query.trim().toLowerCase();
    if (!needle) return list;
    return list.filter((thread) => {
      const label = (thread.name || spansToText(thread.root.content)).toLowerCase();
      return label.includes(needle) || thread.root.sender_name.toLowerCase().includes(needle);
    });
  }, [filter, openThreads, closedThreads, query]);

  const resetCreate = () => {
    setNewName("");
    setNewMessage("");
    setNewPrivate(false);
    setPickedMembers([]);
  };

  const handleCreate = async (event: FormEvent) => {
    event.preventDefault();
    const name = newName.trim();
    if (!name || creating) return;
    setCreating(true);
    try {
      const message = newMessage.trim();
      const res = await spacesAPI.startThread(spaceId, {
        conversation_id: conversationId || undefined,
        name,
        is_private: canCreatePrivate ? newPrivate : false,
        member_user_ids: newPrivate ? pickedMembers : undefined,
        content: message ? [{ type: "text", text: message }] : undefined,
      });
      onCreateOpenChange(false);
      resetCreate();
      void load();
      onOpenThread(res.thread);
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not start that thread.",
        tone: "error",
      });
    } finally {
      setCreating(false);
    }
  };

  const otherMembers = useMemo(
    () => members.filter((member) => member.user_id !== currentUserId),
    [members, currentUserId],
  );

  return (
    <section aria-label="Channel threads" className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-col gap-2 border-b border-edge-faint px-3 py-2.5">
        <SegmentTrack role="tablist" aria-label="Thread state">
          <Segment role="tab" aria-selected={filter === "open"} onClick={() => setFilter("open")}>
            {`Open (${openThreads.length})`}
          </Segment>
          <Segment
            role="tab"
            aria-selected={filter === "closed"}
            onClick={() => setFilter("closed")}
          >
            {`Closed (${closedThreads.length})`}
          </Segment>
        </SegmentTrack>
        <SearchField
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          placeholder={`Search threads in ${channelName}`}
          aria-label="Search threads"
        />
      </div>

      <div className="misty-scrollbar-flush min-h-0 flex-1 overflow-y-auto px-2 py-2">
        {loading ? (
          <PaneLoading label="Loading threads" inline />
        ) : error ? (
          <ErrorState
            inline
            title="Could not load threads"
            line={error}
            action={{ label: "Try again", variant: "secondary", onClick: () => void load() }}
          />
        ) : shown.length === 0 ? (
          <EmptyState
            inline
            icon={MessagesSquare}
            title={
              query.trim()
                ? "No matching threads"
                : filter === "open"
                  ? "No open threads"
                  : "No closed threads"
            }
          />
        ) : (
          <div className="flex flex-col gap-1">
            {shown.map((thread) => {
              const title = thread.name || spansToText(thread.root.content) || "Thread";
              const snippet = spansToText(thread.root.content);
              return (
                <Pressable
                  key={thread.root.id}
                  onClick={() => onOpenThread(thread)}
                  className="flex w-full flex-col gap-1 rounded-md px-2.5 py-2 text-left hover:bg-row-hover"
                >
                  <div className="flex min-w-0 items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      {thread.is_private ? (
                        <Lock className="shrink-0" aria-hidden="true" />
                      ) : thread.state === "closed" || thread.state === "locked" ? (
                        <Archive className="shrink-0" aria-hidden="true" />
                      ) : null}
                      <Text size="control" weight="semibold" tone="bright" className="min-w-0">
                        {title}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {thread.state === "locked" ? <Badge tone="amber">Locked</Badge> : null}
                      <CountMark
                        count={thread.unread_count}
                        label={`${thread.unread_count} unread`}
                      />
                    </div>
                  </div>
                  {snippet && snippet !== title ? (
                    <Text size="meta" tone="muted" className="min-w-0">
                      {snippet}
                    </Text>
                  ) : null}
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <ChatAvatar
                        id={thread.root.sender_user_id || thread.root.sender_name}
                        name={thread.root.sender_name}
                        size="xs"
                      />
                      <Text size="caption" tone="muted">
                        {thread.root.sender_name}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <Text size="caption" tone="muted">
                        {thread.reply_count === 1 ? "1 reply" : `${thread.reply_count} replies`}
                      </Text>
                      <Text size="caption" tone="muted">
                        {formatThreadTime(thread.last_reply_at)}
                      </Text>
                    </div>
                  </div>
                </Pressable>
              );
            })}
          </div>
        )}
      </div>

      <Dialog
        open={createOpen}
        onOpenChange={(open) => {
          onCreateOpenChange(open);
          if (!open) resetCreate();
        }}
      >
        <DialogContent>
          <form onSubmit={(event) => void handleCreate(event)} className="flex flex-col gap-4">
            <DialogHeader>
              <DialogTitle>New thread</DialogTitle>
              <DialogDescription>{`Start a named thread in ${channelName}.`}</DialogDescription>
            </DialogHeader>
            <Field label="Thread name">
              <Input
                value={newName}
                onChange={(event) => setNewName(event.target.value)}
                maxLength={120}
                placeholder="Design review"
                autoFocus
                required
              />
            </Field>
            <Field label="First message (optional)">
              <Textarea
                value={newMessage}
                onChange={(event) => setNewMessage(event.target.value)}
                rows={3}
                placeholder="Kick off the conversation"
              />
            </Field>
            {canCreatePrivate ? (
              <Surface tone="card" radius="md" className="flex flex-col gap-3 p-3">
                <div className="flex items-center justify-between gap-3">
                  <div className="flex flex-col gap-0.5">
                    <Text size="control" weight="medium" tone="bright">
                      Private thread
                    </Text>
                    <Text size="meta" tone="muted" wrap>
                      Only people you invite and Space administrators can see this thread.
                    </Text>
                  </div>
                  <Switch checked={newPrivate} onCheckedChange={setNewPrivate} />
                </div>
                {newPrivate && otherMembers.length > 0 ? (
                  <div className="flex max-h-40 flex-col gap-1 overflow-y-auto pt-1">
                    {otherMembers.map((member) => {
                      const picked = pickedMembers.includes(member.user_id);
                      return (
                        <Pressable
                          key={member.user_id}
                          onClick={() =>
                            setPickedMembers((current) =>
                              picked
                                ? current.filter((id) => id !== member.user_id)
                                : [...current, member.user_id],
                            )
                          }
                          className="flex items-center justify-between rounded-sm px-2 py-1.5 hover:bg-row-hover"
                        >
                          <div className="flex items-center gap-2">
                            <ChatAvatar
                              id={member.user_id}
                              name={member.username || member.name}
                              size="xs"
                            />
                            <Text size="meta" tone="default">
                              {member.username || member.name}
                            </Text>
                          </div>
                          {picked ? <Badge tone="blue">Invited</Badge> : null}
                        </Pressable>
                      );
                    })}
                  </div>
                ) : null}
              </Surface>
            ) : null}
            <DialogFooter>
              <Button type="button" variant="secondary" onClick={() => onCreateOpenChange(false)}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={!newName.trim() || creating}>
                Create thread
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </section>
  );
}
