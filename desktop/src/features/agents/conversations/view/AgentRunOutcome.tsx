import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
import { Button, Text } from "@misty/ui";
import { StatusRow, StatusTable } from "@/features/agents/progress/StatusTable";
import { endedWords } from "@misty/work/turns/turn_body";
import type { UnfinishedItem } from "@misty/work/progress/unfinished";

export function AgentRunOutcome({
  compact,
  message,
  remaining,
  failure,
  retryPrompt,
  working,
  onRetry,
}: {
  compact?: boolean;
  message: GlobalAiMessage;
  remaining: UnfinishedItem[];
  failure: string;
  retryPrompt?: string;
  working: boolean;
  onRetry: (prompt: string) => void;
}) {
  const retry =
    retryPrompt && message.retryable !== false ? (
      <Button variant="primary" disabled={working} onClick={() => onRetry(retryPrompt)}>
        Try again
      </Button>
    ) : undefined;
  if (remaining.length)
    return (
      <StatusTable label="Not finished" head="Not finished" actions={retry}>
        {remaining.map((item) => (
          <StatusRow key={item.requirement} state="failed" sub={item.reason || undefined}>
            {item.requirement}
          </StatusRow>
        ))}
      </StatusTable>
    );
  if (message.state === "canceled")
    return (
      <StatusTable label="Stopped">
        <StatusRow state="stopped" verb="Stopped" sub={endedWords.kept}>
          {message.stoppedBy ? `${message.stoppedBy} stopped this task` : endedWords.stopped}
        </StatusRow>
      </StatusTable>
    );
  if (compact)
    return (
      <div role="status" className="mt-2 flex items-center gap-2">
        <Text size="caption" tone="danger" wrap>
          {failure || "Run failed"}
        </Text>
        {retryPrompt && message.retryable !== false && (
          <Button
            size="sm"
            variant="secondary"
            disabled={working}
            onClick={() => onRetry(retryPrompt)}
          >
            Try again
          </Button>
        )}
      </div>
    );
  return (
    <StatusTable label="Run didn't finish" actions={retry}>
      <StatusRow state="failed" verb="Failed" sub={failure || undefined}>
        {endedWords.failed}
      </StatusRow>
    </StatusTable>
  );
}
