import { createContext, useMemo, useState } from "react";
import { Archive, GitPullRequest, Network } from "lucide-react";
import { ActionBar, Button, Text } from "@misty-ui/desktop";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { BulkPullRequestDialog } from "@/desktop/shell/DesktopLayout/build-page/review/BulkPullRequestDialog";
import { useMakeSwarm } from "@/desktop/shell/DesktopLayout/build-page/swarm/useMakeSwarm";
import { archiveChats } from "./ArchiveChat";

export type ChatSelection = {
  selected: ReadonlySet<string>;
  toggle(id: string): void;
};

/** Set while chats are being picked. Each row then picks its chat instead of opening it. */
export const ChatSelectionContext = createContext<ChatSelection | null>(null);

export function useChatSelection() {
  const [selected, setSelected] = useState<ReadonlySet<string> | null>(null);
  const selection = useMemo<ChatSelection | null>(
    () =>
      selected && {
        selected,
        toggle: (id) =>
          setSelected((current) => {
            const next = new Set(current);
            if (!next.delete(id)) next.add(id);
            return next;
          }),
      },
    [selected],
  );
  return {
    selection,
    start: () => setSelected(new Set()),
    end: () => setSelected(null),
  };
}

/** What can be done with the picked chats, over the list. */
export function ChatSelectionBar({
  scope,
  threads,
  selection,
  onOpen,
  onEnd,
}: {
  scope: string;
  threads: readonly BuildThread[];
  selection: ChatSelection;
  onOpen(thread: BuildThread): void;
  onEnd(): void;
}) {
  const [pulls, setPulls] = useState<string[] | null>(null);
  const picked = threads.filter((thread) => selection.selected.has(thread.id));
  const makeSwarm = useMakeSwarm({ threads: picked, onOpen, onEnd });
  return (
    <div role="group" aria-label="Selected chats" className="flex flex-col gap-1.5 px-2 pb-2">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" weight="medium">
          {picked.length === 0 ? "Pick chats" : `${picked.length} selected`}
        </Text>
        <Button size="sm" variant="quiet" onClick={onEnd}>
          Done
        </Button>
      </div>
      <ActionBar
        label="Actions for the picked chats"
        size="sm"
        items={[
          {
            id: "pulls",
            icon: GitPullRequest,
            label: "Pull requests",
            variant: "secondary",
            priority: 1,
            disabled: picked.length === 0,
            onSelect: () => setPulls(picked.map((thread) => thread.id)),
          },
          {
            id: "swarm",
            icon: Network,
            label: "Make a swarm",
            variant: "secondary",
            priority: 2,
            disabled: !makeSwarm,
            onSelect: makeSwarm,
          },
          {
            id: "archive",
            icon: Archive,
            label: "Archive",
            variant: "secondary",
            priority: 3,
            disabled: picked.length === 0,
            onSelect: () => {
              archiveChats(scope, picked);
              onEnd();
            },
          },
        ]}
      />
      {pulls ? <BulkPullRequestDialog threadIds={pulls} onClose={() => setPulls(null)} /> : null}
    </div>
  );
}
