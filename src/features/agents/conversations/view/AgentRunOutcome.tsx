import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { Button, Text } from "@misty/ui";
import { LedgerTable } from "@/features/agents/checkpoints/LedgerTable";
import type { LedgerRow } from "@/features/agents/checkpoints/ledger";
import { StatusRow, StatusTable } from "@/features/agents/progress/StatusTable";
import type { UnfinishedItem } from "@/features/agents/progress/unfinished";

export function AgentRunOutcome({
  compact,
  message,
  remaining,
  failure,
  retryPrompt,
  working,
  onRetry,
  ledger = [],
  conversationId,
  onResume,
  onLedgerChange,
}: {
  compact?: boolean;
  message: GlobalAiMessage;
  remaining: UnfinishedItem[];
  failure: string;
  retryPrompt?: string;
  working: boolean;
  onRetry: (prompt: string) => void;
  ledger?: LedgerRow[];
  conversationId?: string;
  onResume?: (rows: LedgerRow[], only?: string[]) => void;
  onLedgerChange?: (rows: LedgerRow[]) => void;
}) {
  if (ledger.length && onResume && onLedgerChange && message.state !== "canceled")
    return (
      <LedgerTable
        rows={ledger}
        conversationId={conversationId}
        working={working}
        onResume={onResume}
        onChange={onLedgerChange}
      />
    );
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
        <StatusRow state="stopped" verb="Stopped" sub="Changes already made were not undone.">
          {message.stoppedBy ? `${message.stoppedBy} stopped this task` : "You stopped this task"}
        </StatusRow>
      </StatusTable>
    );
  if (compact)
    return (
      <div role="status" className="mt-2 flex flex-wrap items-center gap-2">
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
        This task didn’t finish
      </StatusRow>
    </StatusTable>
  );
}
