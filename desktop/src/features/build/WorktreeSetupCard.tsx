import { useEffect, useRef } from "react";
import { AlertTriangle, CheckCircle2, Play, RotateCcw, TerminalSquare } from "lucide-react";
import { Badge, Button, CodeText, Spinner, Surface, Text } from "@misty-ui/desktop";

export interface WorktreeSetupProgress {
  status: "running" | "succeeded" | "failed";
  runId: string;
  repoPath: string;
  worktreePath: string;
  command: string;
  output: string;
  error?: string;
  waitingPrompt?: boolean;
}

export function WorktreeSetupCard({
  setup,
  onRetry,
  onOpenTerminal,
  onContinueAnyway,
  onDismiss,
}: {
  setup: WorktreeSetupProgress;
  onRetry(): void;
  onOpenTerminal(): void;
  onContinueAnyway?: () => void;
  onDismiss(): void;
}) {
  const logRef = useRef<HTMLPreElement | null>(null);
  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [setup.output]);

  const tone = setup.status === "failed" ? "red" : setup.status === "succeeded" ? "green" : "blue";
  const badgeText =
    setup.status === "running"
      ? "Running setup"
      : setup.status === "failed"
        ? "Setup failed"
        : "Setup ready";

  return (
    <div className="mb-2 flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover p-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          {setup.status === "running" ? (
            <Spinner className="text-tone-blue" label={false} />
          ) : setup.status === "failed" ? (
            <AlertTriangle className="text-tone-red" aria-hidden="true" />
          ) : (
            <CheckCircle2 className="text-tone-green" aria-hidden="true" />
          )}
          <Text size="meta" weight="medium">
            {`Worktree setup: ${setup.command}`}
          </Text>
          <Badge tone={tone}>{badgeText}</Badge>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button variant="quiet" size="sm" icon={TerminalSquare} onClick={onOpenTerminal}>
            Open terminal
          </Button>
          {setup.status === "failed" ? (
            <>
              <Button variant="secondary" size="sm" icon={RotateCcw} onClick={onRetry}>
                Retry
              </Button>
              {setup.waitingPrompt && onContinueAnyway ? (
                <Button variant="primary" size="sm" icon={Play} onClick={onContinueAnyway}>
                  Continue anyway
                </Button>
              ) : null}
            </>
          ) : setup.status === "succeeded" ? (
            <Button variant="quiet" size="sm" onClick={onDismiss}>
              Dismiss
            </Button>
          ) : null}
        </div>
      </div>
      {setup.waitingPrompt && setup.status === "running" ? (
        <Text size="caption" tone="muted">
          Your first message will send automatically as soon as setup finishes.
        </Text>
      ) : null}
      {setup.error ? (
        <Text size="caption" className="text-tone-red" wrap>
          {setup.error}
        </Text>
      ) : null}
      {setup.output || setup.status !== "running" ? (
        <Surface tone="page" radius="sm">
          <CodeText
            ref={logRef}
            tone="muted"
            className="misty-scrollbar-stable max-h-40 overflow-auto px-2.5 py-2"
          >
            {setup.output || "(No output)"}
          </CodeText>
        </Surface>
      ) : null}
    </div>
  );
}
