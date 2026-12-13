import { Plus } from "lucide-react";
import { useState, type ReactNode } from "react";
import { NewThreadDialog, type NewThreadChoice } from "@/features/agents";
import { SidebarTextThreads, spacesAPI } from "@/features/spaces";
import type { SpaceThread } from "@/features/spaces";
import { IconButton, RowTools } from "@misty/ui";

export function SidebarTextChannel({
  spaceId,
  conversationId,
  threads,
  openThread,
  row,
  onOpenThread,
}: {
  spaceId: string;
  conversationId: string;
  threads: SpaceThread[];
  openThread: string | null;
  row: ReactNode;
  onOpenThread(rootId: string): void;
}) {
  const [creating, setCreating] = useState(false);
  const create = async (choice: NewThreadChoice) => {
    const content = [{ type: "text" as const, text: choice.title || "New thread" }];
    const { message } = conversationId
      ? await spacesAPI.sendConversationMessage(spaceId, conversationId, content)
      : await spacesAPI.sendMessage(spaceId, content);
    onOpenThread(message.id);
  };
  return (
    <div className="flex flex-col">
      <div className="group/row relative flex flex-col">
        {row}
        <RowTools reveal="cover" ground="chrome">
          <IconButton label="New thread" onClick={() => setCreating(true)}>
            <Plus />
          </IconButton>
        </RowTools>
      </div>
      <SidebarTextThreads
        threads={threads}
        conversationId={conversationId}
        openThread={openThread}
        onOpenThread={onOpenThread}
      />
      {creating ? <NewThreadDialog onCreate={create} onClose={() => setCreating(false)} /> : null}
    </div>
  );
}
