import { useEffect, useState } from "react";
import { Clock, Cpu, RotateCcw, Settings } from "lucide-react";
import { Badge, Button, IconButton, Meter, Surface, Text } from "@misty-ui/desktop";
import { openSettings } from "@/features/settings";
import { openHubSection } from "@/shared/lib/hubRoute";
import { formatCountdownDuration, formatResetClockTime } from "./limitWaitStore";
import { formatTupleSummary } from "./modelRoutingEngine";
import { SwitchTargetMenu } from "./RoutingActionMenus";
import { useAgentRoutingContext } from "./RoutingContext";

/**
 * Unified inline routing card mounted above the composer inside an `AgentRoutingProvider`.
 * Covers:
 * - CHAT-05 live 15-second cancel countdown before switching account/model or starting a wait
 * - CHAT-06 persisted wait-for-reset countdown up to 7 days with Try now, Switch to…, and Cancel wait
 * - CHAT-05 switch-back prompt when the original account/model limit resets
 * - Compact status indicator when "Wait it out here" is enabled for this chat
 */
export function RoutingCountdownCard() {
  const routing = useAgentRoutingContext();
  const [now, setNow] = useState(Date.now);

  const countdown = routing?.countdown ?? null;
  const limitWait = routing?.limitWait;
  const switchBackOffer =
    routing?.switchBackOffer &&
    routing.switchBackOffer.readyToReturn &&
    !routing.switchBackOffer.dismissed
      ? routing.switchBackOffer
      : null;

  useEffect(() => {
    if (!countdown && !limitWait) return;
    const fast =
      Boolean(countdown) || Boolean(limitWait && limitWait.resetAtMs - Date.now() <= 2 * 60_000);
    const interval = window.setInterval(() => setNow(Date.now()), fast ? 250 : 15_000);
    return () => window.clearInterval(interval);
  }, [countdown, limitWait]);

  if (!routing) return null;

  const openRoutingSettings = () => openSettings("agents-behavior", "Model routing");

  if (countdown) {
    const remainingMs =
      countdown.pausedRemainingMs !== null
        ? countdown.pausedRemainingMs
        : Math.max(0, countdown.deadlineMs - now);
    const remainingSeconds = Math.max(1, Math.ceil(remainingMs / 1000));
    const share =
      countdown.durationMs > 0 ? Math.min(1, Math.max(0, remainingMs / countdown.durationMs)) : 0;
    const fromLabel = formatTupleSummary(countdown.from);
    const isPaused = countdown.pausedRemainingMs !== null;

    let headline = "";
    let routeSummary = "";
    if (isPaused) {
      headline = "Paused while you choose";
      routeSummary = `Currently on ${fromLabel}`;
    } else if (countdown.action.kind === "wait") {
      const clock = formatResetClockTime(countdown.action.resetAtMs, now);
      headline = `Waiting until ${clock} starts in ${remainingSeconds}s`;
      routeSummary = `Staying on ${fromLabel} until the limit resets`;
    } else {
      const targetLabel = formatTupleSummary(countdown.action.target);
      headline = `Switching to ${targetLabel} in ${remainingSeconds}s`;
      routeSummary =
        countdown.action.kind === "switch_model"
          ? `From ${fromLabel} to ${targetLabel} (${countdown.action.tierName})`
          : `From ${fromLabel} to ${targetLabel}`;
    }

    const signedOut = countdown.problem === "signed_out";

    return (
      <Surface
        tone="faint"
        edge="hairline"
        state="waiting"
        radius="lg"
        role="status"
        aria-live="polite"
        className="mb-2 grid gap-2 p-3"
      >
        <Meter label="Time before automatic routing step" share={share} high={0} full={2} />

        <div className="flex items-start justify-between gap-2">
          <div className="grid min-w-0 flex-1 gap-0.5">
            <div className="flex items-center gap-2">
              <Badge tone="amber">{countdown.problemLabel}</Badge>
              <Text size="caption" tone="muted" full>
                {fromLabel}
              </Text>
            </div>
            <Text size="control" weight="semibold" tone="bright" className="tabular-nums" wrap>
              {headline}
            </Text>
            <Text size="meta" tone="muted" wrap>
              {routeSummary}
            </Text>
          </div>
          <IconButton label="Model routing settings" variant="quiet" onClick={openRoutingSettings}>
            <Settings />
          </IconButton>
        </div>

        <div className="flex items-center justify-end gap-2">
          {signedOut ? (
            <Button
              size="sm"
              variant="secondary"
              disabled={countdown.executing}
              onClick={() => {
                routing.cancelCountdown();
                openHubSection("engines-clis");
              }}
            >
              Sign in instead
            </Button>
          ) : (
            <Button
              size="sm"
              variant="secondary"
              disabled={countdown.executing}
              onClick={routing.cancelCountdown}
            >
              Cancel
            </Button>
          )}
          {countdown.action.kind === "wait" ? (
            <>
              {routing.openModelPicker ? (
                <Button
                  size="sm"
                  variant="secondary"
                  icon={Cpu}
                  disabled={countdown.executing}
                  onClick={() => {
                    routing.pauseCountdown(true);
                    routing.openModelPicker?.();
                  }}
                >
                  Choose another model
                </Button>
              ) : null}
              <Button
                size="sm"
                variant="primary"
                icon={Clock}
                disabled={countdown.executing}
                onClick={() => void routing.executeCountdownNow()}
              >
                Start waiting now
              </Button>
            </>
          ) : (
            <>
              {routing.hostId === "local" ? (
                <SwitchTargetMenu
                  routing={routing}
                  prompt={countdown.prompt}
                  size="sm"
                  align="end"
                  side="top"
                  disabled={countdown.executing}
                  onOpenChange={routing.pauseCountdown}
                />
              ) : null}
              <Button
                size="sm"
                variant="primary"
                disabled={countdown.executing}
                onClick={() => void routing.executeCountdownNow()}
              >
                Switch now
              </Button>
            </>
          )}
        </div>
      </Surface>
    );
  }

  if (limitWait) {
    const remainingMs = Math.max(0, limitWait.resetAtMs - now);
    const totalSpanMs = Math.max(1, limitWait.resetAtMs - limitWait.createdAtMs);
    const progressShare = Math.min(1, Math.max(0, 1 - remainingMs / totalSpanMs));
    const hostOffline = limitWait.hostId !== "local" && !routing.hostOnline;
    const headline = hostOffline
      ? "Waiting for this computer to come back online"
      : remainingMs <= 15_000
        ? `Resuming in ${Math.max(1, Math.ceil(remainingMs / 1000))}s`
        : `Resuming at ${formatResetClockTime(limitWait.resetAtMs, now)} (in ${formatCountdownDuration(remainingMs)})`;

    return (
      <Surface
        tone="faint"
        edge="hairline"
        state="waiting"
        radius="lg"
        role="status"
        aria-live="polite"
        className="mb-2 grid gap-2 p-3"
      >
        <Meter label="Progress toward limit reset" share={progressShare} progress />

        <div className="flex items-start justify-between gap-2">
          <div className="grid min-w-0 flex-1 gap-0.5">
            <div className="flex items-center gap-2">
              <Badge tone="amber">Waiting for reset</Badge>
              <Text size="caption" tone="muted" full>
                {limitWait.engineLabel} ({limitWait.profileLabel})
              </Text>
            </div>
            <Text size="control" weight="semibold" tone="bright" className="tabular-nums" wrap>
              {headline}
            </Text>
            <Text size="meta" tone="muted" full>
              Held message: {limitWait.prompt}
            </Text>
          </div>
          <IconButton label="Model routing settings" variant="quiet" onClick={openRoutingSettings}>
            <Settings />
          </IconButton>
        </div>

        <div className="flex items-center justify-end gap-2">
          <Button size="sm" variant="secondary" onClick={routing.cancelWait}>
            Cancel wait
          </Button>
          {routing.hostId === "local" ? (
            <SwitchTargetMenu
              routing={routing}
              prompt={limitWait.prompt}
              size="sm"
              align="end"
              side="top"
            />
          ) : null}
          <Button
            size="sm"
            variant="primary"
            disabled={routing.working || hostOffline}
            onClick={() => void routing.tryWaitNow()}
          >
            Try now
          </Button>
        </div>
      </Surface>
    );
  }

  if (switchBackOffer) {
    const originalLabel = formatTupleSummary(switchBackOffer.original);
    const currentLabel = formatTupleSummary(switchBackOffer.current);
    return (
      <Surface
        tone="faint"
        edge="hairline"
        radius="lg"
        role="status"
        aria-live="polite"
        className="mb-2 grid gap-2 p-3"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="grid min-w-0 flex-1 gap-0.5">
            <div className="flex items-center gap-2">
              <Badge tone="green">Limit reset</Badge>
              <Text size="caption" tone="muted" full>
                {originalLabel} is available again
              </Text>
            </div>
            <Text size="control" weight="semibold" tone="bright" wrap>
              Switch back to {originalLabel}?
            </Text>
            {routing.switchBackLowWarning ? (
              <Text size="meta" tone="waiting" wrap>
                {routing.switchBackLowWarning}
              </Text>
            ) : (
              <Text size="meta" tone="muted" wrap>
                Your next message will use {originalLabel} instead of {currentLabel}.
              </Text>
            )}
          </div>
          <IconButton label="Model routing settings" variant="quiet" onClick={openRoutingSettings}>
            <Settings />
          </IconButton>
        </div>

        <div className="flex items-center justify-end gap-2">
          <Button size="sm" variant="secondary" onClick={routing.declineSwitchBack}>
            Stay here
          </Button>
          <Button
            size="sm"
            variant="primary"
            icon={RotateCcw}
            onClick={() => void routing.acceptSwitchBack()}
          >
            Switch back
          </Button>
        </div>
      </Surface>
    );
  }

  if (routing.waitItOutHere) {
    return (
      <Surface
        tone="faint"
        edge="hairline"
        radius="lg"
        className="mb-2 flex items-center justify-between gap-2 px-3 py-1.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Badge tone="amber">Wait it out here</Badge>
          <Text size="caption" tone="muted" full>
            Stays on {routing.engineLabel} when a limit hits instead of switching models.
          </Text>
        </div>
        <Button size="sm" variant="quiet" onClick={() => routing.setWaitItOutHere(false)}>
          Follow device routing
        </Button>
      </Surface>
    );
  }

  return null;
}
