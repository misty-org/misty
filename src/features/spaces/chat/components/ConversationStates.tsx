import { EmptyState, ErrorState, Surface } from "@misty/ui";
import { ChatMessagesLoading } from "./ChatMessagesLoading";

export function ConversationLoadState(props: { error: string; onRetry: () => void }) {
  if (!props.error)
    return (
      <Surface tone="page" className="flex h-full min-h-0 flex-col overflow-hidden">
        <ChatMessagesLoading framed />
      </Surface>
    );
  return (
    <Surface tone="page" className="h-full">
      <ErrorState
        title="Conversation couldn’t load"
        line={props.error}
        action={{ label: "Try again", onClick: props.onRetry, variant: "secondary" }}
      />
    </Surface>
  );
}

export function ConversationUnavailable(props: { onBack: () => void }) {
  return (
    <Surface tone="page" className="h-full">
      <EmptyState
        title="Conversation isn’t available"
        line="Choose another conversation from Chat."
        action={{ label: "Back to chat", onClick: props.onBack, variant: "secondary" }}
      />
    </Surface>
  );
}

export function AgentChannelClosed(props: { projectName?: string; onBack?: () => void }) {
  return (
    <Surface tone="page" className="h-full">
      <EmptyState
        title={
          props.projectName
            ? `Only members of ${props.projectName} can read this`
            : "You don’t have access to this channel"
        }
        action={
          props.onBack
            ? { label: "Back to chat", onClick: props.onBack, variant: "secondary" }
            : undefined
        }
      />
    </Surface>
  );
}
