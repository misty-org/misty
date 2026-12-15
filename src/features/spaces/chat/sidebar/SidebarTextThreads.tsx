import { useMemo, useState } from "react";
import { CountMark, DisclosureButton, NavBranch, NavRow, NavRowLabel } from "@misty/ui";
import type { SpaceThread } from "@/features/spaces/api/dto/entities";
import { spansToText } from "@/features/spaces/chat/components/message_text";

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
  const shown = all ? mine : mine.slice(0, firstThreads);
  return (
    <NavBranch>
      {shown.map((thread) => {
        const picked = openThread === thread.root.id;
        return (
          <NavRow
            key={thread.root.id}
            nested
            hover="fill"
            current={picked}
            className="text-meta"
            onClick={(event) => onOpenThread(thread.root.id, event)}
          >
            <NavRowLabel bright={picked || thread.unread_count > 0} className="min-w-0 text-meta">
              {spansToText(thread.root.content) || "Message"}
            </NavRowLabel>
            <span className="flex-1" />
            <CountMark count={thread.unread_count} label={`${thread.unread_count} unread`} />
          </NavRow>
        );
      })}
      {mine.length > firstThreads ? (
        <div key="more" className="pl-10">
          <DisclosureButton open={all} onClick={() => setAll((value) => !value)}>
            {all ? "Show fewer" : "Show all"}
          </DisclosureButton>
        </div>
      ) : null}
    </NavBranch>
  );
}
