import {
  Archive,
  CheckCircle2,
  Clock,
  ExternalLink,
  Eye,
  Link2,
  Pin,
  PinOff,
  RotateCcw,
} from "lucide-react";
import { useMemo, useState, type ComponentProps } from "react";
import {
  Button,
  EmptyState,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  SearchField,
  Badge,
  OverflowFadeText,
  SidewaysScroll,
  ThreadRow,
  useNow,
} from "@misty/ui";
import { AgentAvatar } from "@/features/agents";
import { type HubThreadRow } from "./hub_live";
import { indefiniteSnooze, useThreadOptions } from "@/features/settings/thread_options";
import {
  displayThreadState,
  groupOf,
  partitionThreadShelves,
  threadSections,
  useObservedRuns,
  type ThreadSection,
} from "./thread_shelves";
import type { ThreadFolders } from "./thread_folders";
import { registerThreadRow, useThreadListShortcuts } from "./ThreadListShortcuts";
import { ThreadSections } from "./ThreadSections";
import { ThreadGroupMenu, updateThreadGroup } from "./ThreadGroupMenu";
import { ThreadSnoozeMenu } from "./ThreadSnoozeMenu";
import { useThreadPlacement } from "./thread_placement";
import { archiveUnavailable } from "./thread_archive";
import { useThreadLifecycle } from "./use_thread_lifecycle";
import { buildPromptLink, buildThreadLink, copyShareLink } from "./share_links";

export interface UnifiedThreadsViewProps {
  spaceId: string;
  scopeKey?: string;
  folders?: ThreadFolders;
  threads: readonly HubThreadRow[];
  agentOf?: (agentId: string | null) => ComponentProps<typeof AgentAvatar>["agent"];
  onOpenThread: (thread: HubThreadRow) => void;
  allowShortcuts?: (thread: HubThreadRow) => boolean;
  onPreviewThread?: (thread: HubThreadRow) => void;
  onReload?: () => void | Promise<void>;
  compact?: boolean;
  archive?: {
    enabled: boolean;
    personal: boolean;
    busy(row: HubThreadRow): boolean;
    onArchive(row: HubThreadRow): void;
  };
}

type FilterBucket = "all" | ThreadSection;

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

function formatSnoozeHint(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const parsed = new Date(iso);
  if (parsed.getTime() === Date.parse(indefiniteSnooze)) return "Snoozed indefinitely";
  if (Number.isNaN(parsed.getTime())) return null;
  return `Snoozed until ${parsed.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  })}`;
}

export function UnifiedThreadsView(props: UnifiedThreadsViewProps) {
  return <ThreadList key={JSON.stringify([props.spaceId, props.scopeKey])} {...props} />;
}

function ThreadList({
  spaceId,
  scopeKey,
  folders,
  threads,
  agentOf,
  onOpenThread,
  allowShortcuts,
  onPreviewThread,
  onReload,
  compact = false,
  archive,
}: UnifiedThreadsViewProps) {
  const shortcuts = useThreadListShortcuts(allowShortcuts);
  const [query, setQuery] = useState("");
  const [bucketFilter, setBucketFilter] = useState<FilterBucket>("all");
  const [editingGroup, setEditingGroup] = useState<{ row: HubThreadRow; create: boolean }>();
  const nowMs = useNow();
  const options = useThreadOptions();
  const automatic = useThreadPlacement(scopeKey, spaceId, options, nowMs);
  const { busy, mergedThreads, applyLifecycle } = useThreadLifecycle(spaceId, threads, onReload);

  const observed = useObservedRuns(options.workingShelf, mergedThreads);
  const groups = useMemo(
    () =>
      [...new Set(mergedThreads.flatMap((row) => groupOf(row) ?? []))].sort((a, b) =>
        a.localeCompare(b),
      ),
    [mergedThreads],
  );
  const buckets = partitionThreadShelves(
    mergedThreads,
    options,
    observed,
    nowMs,
    automatic.placement,
  );
  const sections = threadSections.filter(({ id }) => id !== "working" || options.workingShelf);
  if (bucketFilter === "working" && (!options.workingShelf || !buckets.working.length))
    setBucketFilter("all");
  const q = query.trim().toLowerCase();
  for (const { id } of sections) {
    if (q)
      buckets[id] = buckets[id].filter((row) => {
        const source = folders?.source(row);
        return (
          (row.title ?? "Untitled thread").toLowerCase().includes(q) ||
          row.group_name?.toLowerCase().includes(q) ||
          source?.projectName.toLowerCase().includes(q) ||
          source?.channel.toLowerCase().includes(q)
        );
      });
  }
  const visibleBuckets = sections.filter(
    ({ id }) => (bucketFilter === "all" || bucketFilter === id) && buckets[id].length > 0,
  );
  const totalCount = sections.reduce((sum, { id }) => sum + buckets[id].length, 0);
  const editing =
    editingGroup &&
    mergedThreads.find(
      (item) =>
        item.id === editingGroup.row.id &&
        item.conversation_id === editingGroup.row.conversation_id,
    );
  const wakeHint = (row: HubThreadRow) =>
    automatic.placement(row) === "snoozed"
      ? undefined
      : (formatSnoozeHint(row.snoozed_until) ?? undefined);

  return (
    <div
      ref={shortcuts.root}
      data-workspace-thread-list=""
      className={
        compact
          ? "flex min-w-0 flex-col gap-3"
          : "mx-auto flex w-full min-w-0 max-w-3xl flex-col gap-4"
      }
      onClick={(event) => event.stopPropagation()}
    >
      <div className="flex min-w-0 flex-col gap-2">
        <SearchField
          findScope="page"
          framed
          containerClassName="min-w-0 w-full"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          placeholder={folders ? "Search threads, groups or projects" : "Search threads or groups"}
          aria-label="Search threads"
        />
        <div role="group" aria-label="Filter threads by status">
          <SidewaysScroll fade className="gap-1">
            <Button
              variant={bucketFilter === "all" ? "primary" : "quiet"}
              aria-pressed={bucketFilter === "all"}
              onClick={() => setBucketFilter("all")}
            >
              All ({totalCount})
            </Button>
            {sections.map(({ id, title }) => (
              <Button
                key={id}
                disabled={id === "working" && !buckets.working.length}
                variant={bucketFilter === id ? "primary" : "quiet"}
                aria-pressed={bucketFilter === id}
                onClick={() => setBucketFilter(id)}
              >
                {title} ({buckets[id].length})
              </Button>
            ))}
          </SidewaysScroll>
        </div>
      </div>

      {visibleBuckets.length === 0 ? (
        <EmptyState
          title={query || bucketFilter !== "all" ? "No matching threads" : "No threads yet"}
          line={
            query || bucketFilter !== "all"
              ? "Try a different search term or clear the status filter."
              : "Threads across your channels will appear here grouped by Pinned, Active, Snoozed, and Settled."
          }
        />
      ) : (
        <div className="flex flex-col gap-4">
          {visibleBuckets.map(({ id, title }) => (
            <ThreadSections
              key={id}
              section={id}
              title={title}
              rows={buckets[id]}
              scopeKey={scopeKey}
              grouped={options.groupSections}
              folders={folders}
              searching={!!q}
              focused={bucketFilter === id}
              wakeHint={wakeHint}
              renderRow={(thread, sharedWake, project) => {
                const isPinned = Boolean(thread.pinned_at);
                const placement = automatic.placement(thread);
                const isSettled = placement === "settled" || Boolean(thread.settled_at);
                const isSnoozed =
                  placement === "snoozed" ||
                  (Boolean(thread.snoozed_until) && Date.parse(thread.snoozed_until!) > nowMs);
                const snoozeHint = isSnoozed && !sharedWake ? wakeHint(thread) : null;
                const agent = agentOf?.(thread.agent_id);
                const rowLine =
                  placement === "settled"
                    ? "Auto-settled on this device"
                    : placement === "snoozed"
                      ? "Snoozed until usage resets on this device"
                      : snoozeHint || agent?.name;
                const details = project
                  ? [
                      ...new Set([agent?.name, folders?.source(thread)?.channel].filter(Boolean)),
                    ].join(" / ")
                  : undefined;
                const locked =
                  automatic.busy(thread) || busy.has(thread.id) || !!archive?.busy(thread);
                const copy = () => {
                  void copyShareLink(
                    buildThreadLink({
                      spaceId,
                      channelId: thread.conversation_id,
                      threadId: thread.id,
                    }),
                    "Thread link",
                  );
                };
                const pin = () => {
                  if (locked) return;
                  void applyLifecycle(
                    thread,
                    { pinned: !isPinned },
                    { pinned_at: isPinned ? null : new Date().toISOString() },
                    isPinned ? "Unpinned thread." : "Pinned thread.",
                  );
                };
                const settle = () => {
                  if (locked) return;
                  if (isSettled) {
                    void automatic.reveal(
                      thread,
                      placement === "settled",
                      () =>
                        void applyLifecycle(
                          thread,
                          { settled: false },
                          { settled_at: null },
                          "Reopened thread.",
                        ),
                    );
                    return;
                  }
                  void applyLifecycle(
                    thread,
                    { settled: true },
                    { settled_at: new Date().toISOString() },
                    "Settled thread.",
                  );
                };
                const archiveReason = archive?.enabled
                  ? archiveUnavailable(thread)
                  : archive?.personal
                    ? "Waiting for the local archive."
                    : "Update the Misty server to archive threads.";
                return (
                  <div
                    key={thread.id}
                    className="flex min-w-0 flex-col"
                    data-thread-shortcut-row=""
                    ref={(node) => {
                      if (!node || !allowShortcuts) return;
                      return registerThreadRow(node, {
                        row: thread,
                        open: () => onOpenThread(thread),
                        copy,
                        pin,
                        settle,
                      });
                    }}
                  >
                    <ThreadRow
                      jumpHint={shortcuts.hint(thread)}
                      showActions
                      unread={(thread.last_seq ?? 0) > (thread.read_seq ?? 0)}
                      face={<AgentAvatar agent={agent} face />}
                      title={thread.title || "Untitled thread"}
                      line={
                        project ? (folders?.twoLines ? details : undefined) : rowLine || undefined
                      }
                      inlineDetail={project && !folders?.twoLines ? details : undefined}
                      {...displayThreadState([thread], nowMs)}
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
                          {onPreviewThread && (
                            <MenuItem
                              icon={Eye}
                              label="Preview thread"
                              onSelect={() => onPreviewThread(thread)}
                            />
                          )}
                          <MenuItem
                            icon={Link2}
                            label="Copy thread link"
                            shortcut={shortcuts.copy}
                            onSelect={copy}
                          />
                          <MenuItem
                            icon={Link2}
                            label="Copy prompt link"
                            onSelect={() =>
                              void copyShareLink(
                                buildPromptLink({
                                  spaceId,
                                  channelId: thread.conversation_id,
                                  threadId: thread.id,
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
                            disabled={locked}
                            shortcut={shortcuts.pin}
                            onSelect={pin}
                          />
                          {isSnoozed ? (
                            <MenuItem
                              icon={Clock}
                              label="Unsnooze"
                              disabled={locked}
                              onSelect={() =>
                                void automatic.reveal(
                                  thread,
                                  placement === "snoozed",
                                  () =>
                                    void applyLifecycle(
                                      thread,
                                      { snoozed_until: null },
                                      { snoozed_until: null },
                                      "Unsnoozed thread.",
                                    ),
                                )
                              }
                            />
                          ) : (
                            <ThreadSnoozeMenu
                              presets={options.presets}
                              disabled={locked}
                              onSnooze={(until) =>
                                void applyLifecycle(
                                  thread,
                                  { snoozed_until: until },
                                  { snoozed_until: until },
                                  "Snoozed thread.",
                                )
                              }
                            />
                          )}
                          <MenuItem
                            icon={isSettled ? RotateCcw : CheckCircle2}
                            label={isSettled ? "Reopen" : "Settle"}
                            disabled={locked}
                            shortcut={shortcuts.settle}
                            onSelect={settle}
                          />
                          <MenuSeparator />
                          <ThreadGroupMenu
                            thread={thread}
                            groups={groups}
                            enabled={options.groupSections}
                            locked={locked}
                            edit={(create) => setEditingGroup({ row: thread, create })}
                            apply={applyLifecycle}
                          />
                          {archive && (
                            <MenuItem
                              icon={Archive}
                              label="Archive thread"
                              disabled={locked || !!archiveReason}
                              reason={archiveReason}
                              onSelect={() => {
                                if (!locked && !archiveReason) archive.onArchive(thread);
                              }}
                            />
                          )}
                        </>
                      }
                    />
                    {thread.group_name && !options.groupSections ? (
                      <div
                        data-testid={`thread-group-badge-${thread.id}`}
                        className="flex min-w-0 pl-10 pb-1"
                      >
                        <Badge>
                          <OverflowFadeText full>{thread.group_name}</OverflowFadeText>
                        </Badge>
                      </div>
                    ) : null}
                  </div>
                );
              }}
            />
          ))}
        </div>
      )}

      {editing && editingGroup ? (
        <RenameItemDialog
          key={editing.id}
          title={editingGroup.create ? "New thread group" : "Rename thread group"}
          initialName={editingGroup.create ? "" : (editing.group_name ?? "")}
          fieldLabel="Group name"
          optional={!editingGroup.create}
          onClose={() => setEditingGroup(undefined)}
          onConfirm={(nextName) => updateThreadGroup(editing, nextName, applyLifecycle)}
        />
      ) : null}
    </div>
  );
}
