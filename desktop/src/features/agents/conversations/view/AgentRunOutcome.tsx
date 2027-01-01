import { useMemo } from "react";
import { Settings } from "lucide-react";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import type { UnfinishedItem } from "@misty/agent-kit/progress/unfinished";
import type { Failure } from "@misty/agent-kit/turns/turnItemTypes";
import { endedWords } from "@misty/agent-kit/turns/turnBody";
import { limitProviderForEngine } from "@misty/agent-kit/usage/providerUsage";
import { Button, Text } from "@misty-ui/desktop";
import { StatusRow, StatusTable } from "@features/agents/progress/StatusTable";
import {
  SwitchTargetMenu,
  WaitForResetControl,
  classifyTurnFailure,
  formatResetClockTime,
  formatWaitCapLabel,
  useAgentRoutingContext,
  useModelRoutingConfig,
} from "@features/agents/routing";
import { useTurnItems } from "@features/agents/turns/turnItemsStore";
import { openSettings } from "@features/settings";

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
  const routing = useAgentRoutingContext();
  const { config: routingConfig } = useModelRoutingConfig();
  const turnItems = useTurnItems(message.invocationId);

  const turnError = useMemo<Failure | null>(() => {
    if (!turnItems) return null;
    for (let idx = turnItems.order.length - 1; idx >= 0; idx -= 1) {
      const item = turnItems.items[turnItems.order[idx] ?? ""];
      if (item?.type === "error") return item.failure;
    }
    return null;
  }, [turnItems]);

  const activeProviderId = routing?.engine ? limitProviderForEngine(routing.engine) : undefined;
  const activeUsageSnapshot = useMemo(
    () =>
      routing?.hostId === "local" && activeProviderId
        ? routing.usageSnapshots.find((row) => row.id === activeProviderId)
        : undefined,
    [activeProviderId, routing?.hostId, routing?.usageSnapshots],
  );

  const classified = useMemo(
    () =>
      classifyTurnFailure({
        failureText: failure,
        turnError,
        usageSnapshot: activeUsageSnapshot,
      }),
    [activeUsageSnapshot, failure, turnError],
  );

  const canRetry = Boolean(retryPrompt && message.retryable !== false);
  const isLatestFailed = Boolean(
    routing &&
    (!routing.latestFailedRunId ||
      !message.invocationId ||
      routing.latestFailedRunId === message.invocationId),
  );
  const canSwitch = Boolean(
    canRetry &&
    routing &&
    isLatestFailed &&
    (routing.hostId === "local" || Boolean(routing.openModelPicker)),
  );
  const canWait = Boolean(
    canRetry &&
    routing &&
    isLatestFailed &&
    classified.isRateLimit &&
    !routing.limitWait &&
    !routing.countdown,
  );

  const preferSwitch =
    canSwitch && (classified.kind === "rate_limit" || classified.kind === "billing");
  const buttonSize = compact ? "sm" : "md";

  const now = Date.now();
  const resetWithinCap =
    classified.resetAtMs !== null && classified.resetAtMs - now <= routingConfig.maxWaitMs;
  const resetBeyondCapNote =
    canWait && classified.resetAtMs !== null && !resetWithinCap
      ? `Resets ${formatResetClockTime(classified.resetAtMs, now)}, longer than your ${formatWaitCapLabel(routingConfig.maxWaitMs)} auto-wait limit.`
      : null;

  const exhaustedForRun =
    routing?.exhausted && routing.exhausted.runId === message.invocationId
      ? routing.exhausted
      : null;

  const retryButton =
    canRetry && retryPrompt ? (
      <Button
        size={buttonSize}
        variant={preferSwitch ? "secondary" : compact ? "secondary" : "primary"}
        disabled={working}
        onClick={() => onRetry(retryPrompt)}
      >
        Try again
      </Button>
    ) : null;

  const switchMenu =
    canSwitch && routing && retryPrompt ? (
      <SwitchTargetMenu
        routing={routing}
        prompt={retryPrompt}
        variant={preferSwitch ? "primary" : "secondary"}
        size={buttonSize}
        disabled={working}
      />
    ) : null;

  const waitControl =
    canWait && routing && retryPrompt ? (
      <WaitForResetControl
        routing={routing}
        prompt={retryPrompt}
        reason={failure || classified.label}
        failedRunId={message.invocationId}
        resetAtMs={classified.resetAtMs}
        resetWithinCap={resetWithinCap}
        size={buttonSize}
        disabled={working}
      />
    ) : null;

  const actions =
    retryButton || switchMenu || waitControl ? (
      <div className="flex items-center gap-2">
        {preferSwitch ? switchMenu : retryButton}
        {preferSwitch ? retryButton : switchMenu}
        {waitControl}
        {exhaustedForRun ? (
          <Button
            size={buttonSize}
            variant="quiet"
            icon={Settings}
            onClick={() => openSettings("agents-behavior", "Model routing")}
          >
            Model routing
          </Button>
        ) : null}
      </div>
    ) : undefined;

  if (remaining.length)
    return (
      <StatusTable label="Not finished" head="Not finished" actions={actions}>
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

  if (compact && !exhaustedForRun) {
    const multipleActions = Boolean(switchMenu || waitControl);
    return (
      <div
        role="status"
        className={multipleActions ? "mt-2 grid gap-2" : "mt-2 flex items-center gap-2"}
      >
        <div className="grid gap-0.5">
          <Text size="caption" tone="danger" wrap>
            {failure || "Run failed"}
          </Text>
          {resetBeyondCapNote ? (
            <Text size="caption" tone="muted" wrap>
              {resetBeyondCapNote}
            </Text>
          ) : null}
        </div>
        {actions}
      </div>
    );
  }

  const failureSub =
    [failure || undefined, resetBeyondCapNote || undefined].filter(Boolean).join(" ") || undefined;

  return (
    <StatusTable label="Run didn't finish" actions={actions}>
      <StatusRow state="failed" verb="Failed" sub={failureSub}>
        {endedWords.failed}
      </StatusRow>
      {exhaustedForRun
        ? exhaustedForRun.attempts.map((attempt, index) => (
            <StatusRow key={`${attempt.step}-${index}`} state="skipped" sub={attempt.detail}>
              {`${index + 1}. ${attempt.summary}`}
            </StatusRow>
          ))
        : null}
    </StatusTable>
  );
}
