import { useState } from "react";
import { Button, NavGroupHeading } from "@misty-ui/desktop";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import type { UnifiedSessionStatus } from "@/features/sessions";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { BuildThreadRow } from "@/desktop/shell/DesktopLayout/build-page/BuildThreadRow";
import { chatStateName, type ChatState } from "./chatState";
import { toggleStateGroup } from "./listView";

/** Archived chats only pile up, so a group shows this many before its owner asks for more. */
const SHOWN_AT_FIRST = 50;

export type StateGroup = { state: ChatState; threads: readonly BuildThread[] };

/** The Build list by where each chat stands instead of by folder. A state nobody is in isn't shown. */
export function StateGroups({
  scope,
  groups,
  folded,
  activeThreadId,
  statusByThread,
  subtitle,
  isOffline,
  offlineName,
  onOpen,
  onSplit,
  onRename,
  onArchive,
  onDelete,
}: {
  scope: string;
  groups: readonly StateGroup[];
  folded: readonly ChatState[];
  activeThreadId?: string;
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  subtitle(thread: BuildThread): string | undefined;
  isOffline(thread: BuildThread): boolean;
  offlineName(thread: BuildThread): string | undefined;
  onOpen(thread: BuildThread): void;
  onSplit(thread: BuildThread, place: OpenPlace): void;
  onRename(thread: BuildThread): void;
  onArchive(thread: BuildThread): void;
  onDelete(thread: BuildThread): void;
}) {
  const [whole, setWhole] = useState<ReadonlySet<ChatState>>(() => new Set());
  return (
    <div className="flex flex-col gap-1">
      {groups.map(({ state, threads }) => {
        if (threads.length === 0) return null;
        const open = !folded.includes(state);
        const shown = whole.has(state) ? threads : threads.slice(0, SHOWN_AT_FIRST);
        const name = chatStateName[state];
        return (
          <section key={state} aria-label={name} className="flex flex-col">
            <NavGroupHeading
              name={name}
              count={threads.length}
              collapsible={{ open, onToggle: () => toggleStateGroup(scope, state) }}
              className="px-(--ui-row-inset) opacity-70"
            />
            {open
              ? shown.map((thread) => (
                  <BuildThreadRow
                    key={thread.id}
                    scope={scope}
                    thread={thread}
                    status={statusByThread[thread.id] ?? "idle"}
                    active={thread.id === activeThreadId}
                    subtitle={subtitle(thread)}
                    stateLine
                    level={0}
                    hostOffline={isOffline(thread)}
                    hostOfflineName={offlineName(thread)}
                    onSelect={() => onOpen(thread)}
                    onSplit={(place) => onSplit(thread, place)}
                    onRename={() => onRename(thread)}
                    onArchive={() => onArchive(thread)}
                    onDelete={() => onDelete(thread)}
                  />
                ))
              : null}
            {open && shown.length < threads.length ? (
              <Button
                size="sm"
                variant="quiet"
                onClick={() => setWhole((current) => new Set(current).add(state))}
              >
                {`Show ${threads.length - shown.length} more`}
              </Button>
            ) : null}
          </section>
        );
      })}
    </div>
  );
}
