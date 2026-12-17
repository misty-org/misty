import type { ReactNode } from "react";
import { ArrowUpRight, Reply, X } from "lucide-react";
import { needsDefaultEngine, openEngineSettings } from "@/features/agents/engines/engine_needed";
import { cn, IconButton, RowTools, Surface, Text } from "@misty/ui";
import { ErrorNotice } from "@/features/agents/conversations/ErrorNotice";

export function AgentComposeError({
  error,
  dismiss,
}: {
  error: string | null;
  dismiss: () => void;
}) {
  return (
    <ErrorNotice
      message={error}
      action={
        needsDefaultEngine(error)
          ? { label: "Open engine settings", onSelect: openEngineSettings }
          : undefined
      }
      onDismiss={dismiss}
    />
  );
}

export function AgentReplyTarget({
  agentName,
  reply,
  mine,
  comment,
  commentEditor,
  cancel,
  onSource,
}: {
  agentName: string;
  reply: string;
  mine?: boolean;
  comment?: string;
  commentEditor?: ReactNode;
  cancel: () => void;
  onSource?: () => void;
}) {
  if (!reply) return null;
  return (
    <Surface tone="faint" radius="xl" className="@container/reply mb-2 py-1.5 pr-1.5 pl-3">
      <div
        className={cn(
          "flex min-w-0 items-center gap-2",
          commentEditor && "@max-xs/reply:flex-col @max-xs/reply:items-stretch @max-xs/reply:gap-1",
        )}
      >
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <Text bare tone="muted" className="flex shrink-0">
            <Reply aria-hidden="true" />
          </Text>
          <div className="min-w-0 flex-1">
            <Text as="p" size="caption" className="m-0">
              Replying to {mine ? "yourself" : agentName}
            </Text>
            <Text as="p" size="caption" tone="muted" lines={2} className="m-0">
              {reply}
            </Text>
            {comment && (
              <Text as="p" size="caption" lines={2} className="m-0">
                {comment}
              </Text>
            )}
          </div>
        </div>
        <div className="flex shrink-0 justify-end">
          <RowTools>
            {commentEditor}
            {onSource && (
              <IconButton label="Show cited text" onClick={onSource}>
                <ArrowUpRight />
              </IconButton>
            )}
            <IconButton label="Cancel reply" onClick={cancel}>
              <X />
            </IconButton>
          </RowTools>
        </div>
      </div>
    </Surface>
  );
}
