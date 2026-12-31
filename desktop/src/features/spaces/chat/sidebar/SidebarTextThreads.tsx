import { useMemo, useState } from "react";
import { Lock } from "lucide-react";
import { CountMark, DisclosureButton, NavBranch, NavRow, NavRowLabel } from "@misty-ui/desktop";
import type { SpaceThread } from "@/features/spaces/api/dto/entities";
import { spansToText } from "@/features/spaces/chat/components/messageText";

const firstThreads = 5;

export function SidebarTextThreads({
  threads,
  conversationId,
  openThread,
  onOpenThread,
}: {
  threads: SpaceThread[];
  conversationId: string;
  openThread: string | null;
  onOpenThread(rootId: string, event: React.MouseEvent): void;
}) {
  const [all, setAll] = useState(false);
  const mine = useMemo(
    () =>
      threads
        .filter((thread) => (thread.root.conversation_id ?? "") === conversationId)
        .sort((a, b) => b.last_reply_at.localeCompare(a.last_reply_at)),
    [threads, conversationId],
  );
  if (!mine.length) return null;
  const active = mine.find((thread) => thread.root.id === openThread);
  const shown = all ? mine : mine.slice(0, firstThreads);
  if (!all && active && !shown.includes(active)) shown[firstThreads - 1] = active;
  const hiddenUnread = all
    ? 0
    : mine.reduce(
        (sum, thread) => sum + (shown.includes(thread) || thread.muted ? 0 : thread.unread_count),
        0,
      );
  return (
    <NavBranch>
      {shown.map((thread) => {
        const picked = openThread === thread.root.id;
        const unread = thread.muted ? 0 : thread.unread_count;
        const label = thread.name || spansToText(thread.root.content) || "Thread";
        return (
          <NavRow
            key={thread.root.id}
            nested
            hover="fill"
            current={picked}
            className="text-meta"
            onClick={(event) => onOpenThread(thread.root.id, event)}
          >
            {thread.is_private ? <Lock className="shrink-0" aria-hidden="true" /> : null}
            <NavRowLabel
              bright={picked || unread > 0}
              className={`min-w-0 text-meta ${thread.muted ? "opacity-60" : ""}`}
            >
              {label}
            </NavRowLabel>
            <span className="flex-1" />
            <CountMark count={unread} label={`${unread} unread`} />
          </NavRow>
        );
      })}
      {mine.length > firstThreads ? (
        <div key="more" className="flex min-w-0 items-center justify-between gap-1 pl-10">
          <DisclosureButton open={all} onClick={() => setAll((value) => !value)}>
            {all ? "Show fewer" : "Show all"}
          </DisclosureButton>
          {hiddenUnread > 0 && (
            <CountMark count={hiddenUnread} label={`${hiddenUnread} unread in hidden threads`} />
          )}
        </div>
      ) : null}
    </NavBranch>
  );
}
