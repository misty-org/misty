import {
  CheckCircle2,
  Clock,
  ExternalLink,
  Link2,
  Pin,
  PinOff,
  RotateCcw,
  Tag,
} from "lucide-react";
import { useCallback, useMemo, useState, type ComponentProps } from "react";
import {
  Button,
  EmptyState,
  HomeSection,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  SearchField,
  Text,
  ThreadRow,
  notify,
  type StateMarkKind,
} from "@misty/ui";
import { AgentAvatar } from "@/features/agents";
import {
  isRunning,
  isWaiting,
  lifecycleBucketOf,
  setThreadLifecycle,
  type HubThreadRow,
  type ThreadLifecycleBucket,
} from "./hub_live";
import { buildPromptLink, buildThreadLink, copyShareLink } from "./share_links";

export interface UnifiedThreadsViewProps {
  spaceId: string;
  threads: readonly HubThreadRow[];
  agentOf?: (agentId: string | null) => ComponentProps<typeof AgentAvatar>["agent"];
  onOpenThread: (thread: HubThreadRow) => void;
  onReload?: () => void | Promise<void>;
  compact?: boolean;
}

type FilterBucket = "all" | ThreadLifecycleBucket;

const BUCKET_META: Array<{ id: ThreadLifecycleBucket; title: string }> = [
  { id: "pinned", title: "Pinned" },
  { id: "active", title: "Active" },
  { id: "snoozed", title: "Snoozed" },
  { id: "settled", title: "Settled" },
];

export function computeSnoozeUntil(
  preset: "1h" | "tomorrow" | "next_week",
  now = new Date(),
): string {
  const target = new Date(now.getTime());
  if (preset === "1h") {
    target.setTime(target.getTime() + 60 * 60 * 1000);
    return target.toISOString();
  }
  if (preset === "tomorrow") {
    target.setDate(target.getDate() + 1);
    target.setHours(9, 0, 0, 0);
    return target.toISOString();
  }
  // Next Monday at 09:00 local time
  const day = target.getDay();
  const daysUntilMonday = (8 - day) % 7 || 7;
  target.setDate(target.getDate() + daysUntilMonday);
  target.setHours(9, 0, 0, 0);
  return target.toISOString();
}

function threadStateMark(thread: HubThreadRow): StateMarkKind | undefined {
  if (isWaiting(thread)) return "waiting";
  if (isRunning(thread)) return "working";
  if (thread.last_outcome === "failed") return "failed";
  return undefined;
}

function formatSnoozeHint(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return null;
  return `Snoozed until ${parsed.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  })}`;
}

export function UnifiedThreadsView({
  spaceId,
  threads,
  agentOf,
  onOpenThread,
  onReload,
  compact = false,
}: UnifiedThreadsViewProps) {
  const [query, setQuery] = useState("");
  const [bucketFilter, setBucketFilter] = useState<FilterBucket>("all");
  const [overrides, setOverrides] = useState<Record<string, Partial<HubThreadRow>>>({});
  const [renamingThread, setRenamingThread] = useState<HubThreadRow | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const mergedThreads = useMemo(
    () =>
      threads.map((thread) =>
        overrides[thread.id] ? { ...thread, ...overrides[thread.id] } : thread,
      ),
    [threads, overrides],
  );

  const filteredThreads = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return mergedThreads;
    return mergedThreads.filter((thread) => {
      const title = (thread.title ?? "Untitled thread").toLowerCase();
      const group = (thread.group_name ?? "").toLowerCase();
      return title.includes(q) || group.includes(q);
    });
  }, [mergedThreads, query]);

  const buckets = useMemo(() => {
    const nowMs = Date.now();
    const map: Record<ThreadLifecycleBucket, HubThreadRow[]> = {
      pinned: [],
      active: [],
      snoozed: [],
      settled: [],
    };
    for (const thread of filteredThreads) {
      map[lifecycleBucketOf(thread, nowMs)].push(thread);
    }
    return map;
  }, [filteredThreads]);

  const applyLifecycle = useCallback(
    async (
      thread: HubThreadRow,
      patch: {
        pinned?: boolean;
        settled?: boolean;
        snoozed_until?: string | null;
        group_name?: string | null;
      },
      optimistic: Partial<HubThreadRow>,
      successMessage: string,
    ) => {
      setBusyId(thread.id);
      setOverrides((prev) => ({
        ...prev,
        [thread.id]: { ...prev[thread.id], ...optimistic },
      }));
      try {
        await setThreadLifecycle(spaceId, thread.conversation_id, thread.id, patch);
        notify({ message: successMessage });
        await onReload?.();
      } catch (cause) {
        setOverrides((prev) => {
          const next = { ...prev };
          delete next[thread.id];
          return next;
        });
        notify({
          message: cause instanceof Error ? cause.message : "Couldn't update thread.",
          tone: "error",
        });
      } finally {
        setBusyId(null);
      }
    },
    [spaceId, onReload],
  );

  const visibleBuckets = useMemo(
    () =>
      BUCKET_META.filter(({ id }) => {
        if (bucketFilter !== "all" && bucketFilter !== id) return false;
        return buckets[id].length > 0;
      }),
    [bucketFilter, buckets],
  );

  const totalCount = filteredThreads.length;

  return (
    <div
      className={compact ? "flex flex-col gap-3" : "mx-auto flex w-full max-w-3xl flex-col gap-4"}
      onClick={(event) => event.stopPropagation()}
    >
      <div className="flex flex-wrap items-center gap-2">
        <SearchField
          framed
          containerClassName="min-w-[180px] flex-1"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          placeholder="Search threads or groups…"
          aria-label="Search threads"
        />
        <div
          role="group"
          aria-label="Filter threads by status"
          className="flex flex-wrap items-center gap-1"
        >
          <Button
            size="sm"
            variant={bucketFilter === "all" ? "primary" : "quiet"}
            aria-pressed={bucketFilter === "all"}
            onClick={() => setBucketFilter("all")}
          >
            All ({totalCount})
          </Button>
          {BUCKET_META.map(({ id, title }) => (
            <Button
              key={id}
              size="sm"
              variant={bucketFilter === id ? "primary" : "quiet"}
              aria-pressed={bucketFilter === id}
              onClick={() => setBucketFilter(id)}
            >
              {title} ({buckets[id].length})
            </Button>
          ))}
        </div>
      </div>

      {visibleBuckets.length === 0 ? (
        <EmptyState
          title={query ? "No matching threads" : "No threads yet"}
          line={
            query
              ? "Try a different search term or clear the status filter."
              : "Threads across your channels will appear here grouped by Pinned, Active, Snoozed, and Settled."
          }
        />
      ) : (
        <div className="flex flex-col gap-4">
          {visibleBuckets.map(({ id, title }) => {
            const list = compact ? buckets[id].slice(0, 5) : buckets[id];
            const hasWaiting = list.some(isWaiting);
            return (
              <HomeSection
                key={id}
                title={title}
                count={buckets[id].length}
                attention={id === "active" && hasWaiting}
              >
                <div className="flex flex-col gap-0.5">
                  {list.map((thread) => {
                    const isPinned = Boolean(thread.pinned_at);
                    const isSettled = Boolean(thread.settled_at);
                    const isSnoozed =
                      Boolean(thread.snoozed_until) &&
                      Date.parse(thread.snoozed_until!) > Date.now();
                    const snoozeHint = isSnoozed ? formatSnoozeHint(thread.snoozed_until) : null;
                    const rowLine = [
                      thread.group_name ? `[${thread.group_name}]` : null,
                      snoozeHint,
                    ]
                      .filter(Boolean)
                      .join(" · ");

                    return (
                      <div key={thread.id} className="relative">
                        <ThreadRow
                          face={<AgentAvatar agent={agentOf?.(thread.agent_id)} face />}
                          title={thread.title || "Untitled thread"}
                          line={rowLine || undefined}
                          state={threadStateMark(thread)}
                          at={thread.last_activity_at}
                          onOpen={() => onOpenThread(thread)}
                          menuLabel={`Actions for ${thread.title || "Untitled thread"}`}
                          menu={
                            <>
                              <MenuItem
                                icon={ExternalLink}
                                label="Open thread"
                                onSelect={() => onOpenThread(thread)}
                              />
                              <MenuItem
                                icon={Link2}
                                label="Copy thread link"
                                onSelect={() =>
                                  void copyShareLink(
                                    buildThreadLink({
                                      spaceId,
                                      channelId: thread.conversation_id,
                                      threadId: thread.id,
                                    }),
                                    "Thread link",
                                  )
                                }
                              />
                              <MenuItem
                                icon={Link2}
                                label="Copy prompt link"
                                onSelect={() =>
                                  void copyShareLink(
                                    buildPromptLink({
                                      spaceId,
                                      channelId: thread.conversation_id,
                                      prompt: thread.title || "Continue this thread",
                                    }),
                                    "Prompt link",
                                  )
                                }
                              />
                              <MenuSeparator />
                              <MenuItem
                                icon={isPinned ? PinOff : Pin}
                                label={isPinned ? "Unpin" : "Pin"}
                                disabled={busyId === thread.id}
                                onSelect={() =>
                                  void applyLifecycle(
                                    thread,
                                    { pinned: !isPinned },
                                    { pinned_at: isPinned ? null : new Date().toISOString() },
                                    isPinned ? "Unpinned thread." : "Pinned thread.",
                                  )
                                }
                              />
                              {isSnoozed ? (
                                <MenuItem
                                  icon={Clock}
                                  label="Unsnooze"
                                  disabled={busyId === thread.id}
                                  onSelect={() =>
                                    void applyLifecycle(
                                      thread,
                                      { snoozed_until: null },
                                      { snoozed_until: null },
                                      "Unsnoozed thread.",
                                    )
                                  }
                                />
                              ) : (
                                <>
                                  <MenuItem
                                    icon={Clock}
                                    label="Snooze 1 hour"
                                    disabled={busyId === thread.id}
                                    onSelect={() => {
                                      const until = computeSnoozeUntil("1h");
                                      void applyLifecycle(
                                        thread,
                                        { snoozed_until: until },
                                        { snoozed_until: until },
                                        "Snoozed for 1 hour.",
                                      );
                                    }}
                                  />
                                  <MenuItem
                                    icon={Clock}
                                    label="Snooze until tomorrow"
                                    disabled={busyId === thread.id}
                                    onSelect={() => {
                                      const until = computeSnoozeUntil("tomorrow");
                                      void applyLifecycle(
                                        thread,
                                        { snoozed_until: until },
                                        { snoozed_until: until },
                                        "Snoozed until tomorrow.",
                                      );
                                    }}
                                  />
                                  <MenuItem
                                    icon={Clock}
                                    label="Snooze until next week"
                                    disabled={busyId === thread.id}
                                    onSelect={() => {
                                      const until = computeSnoozeUntil("next_week");
                                      void applyLifecycle(
                                        thread,
                                        { snoozed_until: until },
                                        { snoozed_until: until },
                                        "Snoozed until next week.",
                                      );
                                    }}
                                  />
                                </>
                              )}
                              <MenuItem
                                icon={isSettled ? RotateCcw : CheckCircle2}
                                label={isSettled ? "Reopen" : "Settle"}
                                disabled={busyId === thread.id}
                                onSelect={() =>
                                  void applyLifecycle(
                                    thread,
                                    { settled: !isSettled },
                                    { settled_at: isSettled ? null : new Date().toISOString() },
                                    isSettled ? "Reopened thread." : "Settled thread.",
                                  )
                                }
                              />
                              <MenuSeparator />
                              <MenuItem
                                icon={Tag}
                                label="Rename group"
                                disabled={busyId === thread.id}
                                onSelect={() => setRenamingThread(thread)}
                              />
                            </>
                          }
                        />
                        {thread.group_name ? (
                          <span
                            data-testid={`thread-group-badge-${thread.id}`}
                            className="pointer-events-none absolute top-1.5 right-10 inline-flex items-center gap-1 rounded-full border border-edge bg-surface px-2 py-0.5 text-[11px] text-ink-muted"
                          >
                            <Tag className="h-3 w-3" aria-hidden="true" />
                            <Text as="span" bare size="meta" tone="muted">
                              {thread.group_name}
                            </Text>
                          </span>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              </HomeSection>
            );
          })}
        </div>
      )}

      {renamingThread ? (
        <RenameItemDialog
          title="Rename thread group"
          initialName={renamingThread.group_name ?? ""}
          fieldLabel="Group name"
          optional
          onClose={() => setRenamingThread(null)}
          onConfirm={async (nextName) => {
            const cleaned = nextName.trim() || null;
            await applyLifecycle(
              renamingThread,
              { group_name: cleaned },
              { group_name: cleaned },
              cleaned ? `Moved to group "${cleaned}".` : "Cleared thread group.",
            );
            setRenamingThread(null);
          }}
        />
      ) : null}
    </div>
  );
}
