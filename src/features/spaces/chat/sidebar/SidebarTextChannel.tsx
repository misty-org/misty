import type { ReactNode } from "react";
import { SidebarTextThreads } from "@/features/spaces";
import type { SpaceThread } from "@/features/spaces";

export function SidebarTextChannel({
  conversationId,
  threads,
  openThread,
  row,
  onOpenThread,
}: {
  conversationId: string;
  threads: SpaceThread[];
  openThread: string | null;
  row: ReactNode;
  onOpenThread(rootId: string, event?: React.MouseEvent): void;
}) {
  return (
    <div className="flex flex-col">
      {row}
      <SidebarTextThreads
        threads={threads}
        conversationId={conversationId}
        openThread={openThread}
        onOpenThread={onOpenThread}
      />
    </div>
  );
}
