import type { ComponentProps, ReactNode } from "react";
import { Button } from "@misty-ui/desktop";
import { AgentConversationView } from "./AgentConversationView";

export function AgentConversationTranscript({
  view,
  emptyContent,
  showCreate,
  onCreate,
}: {
  view: ComponentProps<typeof AgentConversationView>;
  emptyContent?: ReactNode;
  showCreate: boolean;
  onCreate: () => void;
}) {
  if (view.conversation?.messages.length) return <AgentConversationView {...view} />;
  if (emptyContent) return emptyContent;
  if (!showCreate) return null;
  return (
    <div className="grid h-full place-items-center">
      <Button variant="secondary" onClick={onCreate}>
        Create an agent
      </Button>
    </div>
  );
}
