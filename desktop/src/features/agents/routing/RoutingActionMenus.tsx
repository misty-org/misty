import { useEffect, useMemo, useState } from "react";
import { Clock, Cpu } from "lucide-react";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { supportsAccountProfiles } from "@misty/agent-kit/engines/engineNames";
import { limitProviderForEngine, type ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import {
  AgentLogo,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  TagDot,
  Text,
} from "@misty-ui/desktop";
import { engineModels } from "@features/agents/engines/enginesApi";
import {
  accountProfilesAPI,
  profileToneTagColor,
  type AccountProfileView,
} from "@api/native/accountProfiles";
import { MANUAL_WAIT_PRESETS, formatResetClockTime } from "./limitWaitStore";
import { tierAlternativesForChat } from "./modelRoutingEngine";
import { useModelRoutingConfig } from "./modelRoutingStore";
import type { AgentRoutingContextValue } from "./RoutingContext";

function usageSummaryForEngine(
  engineId: string,
  snapshots: readonly ProviderLimits[],
  now: number,
): { label: string; limited: boolean } | null {
  const providerId = limitProviderForEngine(engineId);
  if (!providerId) return null;
  const snapshot = snapshots.find((row) => row.id === providerId);
  if (!snapshot || snapshot.status !== "ok") return null;
  const live = snapshot.windows.filter(
    (window) =>
      Number.isFinite(window.usedPercent) && (window.resetsAt == null || window.resetsAt > now),
  );
  if (!live.length) {
    return snapshot.credits?.balance ? { label: snapshot.credits.balance, limited: false } : null;
  }
  const worst = [...live].sort((a, b) => b.usedPercent - a.usedPercent)[0]!;
  if (worst.status === "rejected" || worst.usedPercent >= 100) {
    return { label: "Limit reached", limited: true };
  }
  const remaining = Math.max(0, Math.round(100 - worst.usedPercent));
  return { label: `${remaining}% left`, limited: false };
}

/**
 * Shared "Switch to…" menu listing signed-in account profiles on the current engine, equivalent
 * models in the active routing tier, other installed engines with usage status, and "Choose model…".
 */
export function SwitchTargetMenu({
  routing,
  prompt,
  variant = "secondary",
  size = "md",
  align = "start",
  side = "bottom",
  disabled = false,
  onOpenChange,
}: {
  routing: AgentRoutingContextValue;
  prompt: string;
  variant?: "primary" | "secondary";
  size?: "sm" | "md";
  align?: "start" | "end";
  side?: "top" | "bottom";
  disabled?: boolean;
  onOpenChange?: (open: boolean) => void;
}) {
  const { config: routingConfig } = useModelRoutingConfig();
  const [open, setOpen] = useState(false);
  const [now, setNow] = useState(Date.now);
  const [profiles, setProfiles] = useState<AccountProfileView[]>([]);
  const [modelsByEngine, setModelsByEngine] = useState<Record<string, EngineModel[]>>({});

  const handleOpenChange = (next: boolean) => {
    setOpen(next);
    if (next) setNow(Date.now());
    onOpenChange?.(next);
  };

  useEffect(() => {
    if (!open || routing.hostId !== "local" || !routing.engine) return;
    let active = true;
    const engine = routing.engine;
    const profilePromise = supportsAccountProfiles(engine)
      ? accountProfilesAPI.list(engine).catch(() => [] as AccountProfileView[])
      : Promise.resolve([] as AccountProfileView[]);
    const modelsPromise = Promise.all(
      routing.engineOptions.map(async (option) => {
        const list = await engineModels(option.value).catch(() => [] as EngineModel[]);
        return [option.value, list] as const;
      }),
    );
    void Promise.all([profilePromise, modelsPromise]).then(([loadedProfiles, loadedModels]) => {
      if (!active) return;
      setProfiles(loadedProfiles.filter((item) => item.enabled));
      setModelsByEngine(Object.fromEntries(loadedModels));
    });
    return () => {
      active = false;
    };
  }, [open, routing.engine, routing.engineOptions, routing.hostId]);

  const switchableProfiles = useMemo(() => {
    if (routing.hostId !== "local" || !routing.engine || !supportsAccountProfiles(routing.engine)) {
      return [];
    }
    const out: { id: string | null; label: string; tone: number; signedOut: boolean }[] = [];
    if (routing.profileId !== null) {
      out.push({ id: null, label: "Local sign-in", tone: 1, signedOut: false });
    }
    for (const profile of profiles) {
      if (profile.id === routing.profileId) continue;
      out.push({
        id: profile.id,
        label: profile.name,
        tone: profileToneTagColor(profile.tone),
        signedOut: profile.signedIn === false,
      });
    }
    return out;
  }, [profiles, routing.engine, routing.hostId, routing.profileId]);

  const installedIds = useMemo(
    () => new Set(routing.engineOptions.map((opt) => opt.value as string)),
    [routing.engineOptions],
  );

  const tierAlts = useMemo(() => {
    if (!routing.engine || routing.hostId !== "local") return [];
    return tierAlternativesForChat({
      config: routingConfig,
      engine: routing.engine,
      modelId: routing.model,
      installedEngineIds: installedIds,
      modelsByEngine,
      usageSnapshots: routing.usageSnapshots,
      now,
    });
  }, [
    installedIds,
    modelsByEngine,
    now,
    routing.engine,
    routing.hostId,
    routing.model,
    routing.usageSnapshots,
    routingConfig,
  ]);

  const otherEngines = useMemo(() => {
    if (routing.hostId !== "local") return [];
    const listedEngines = new Set(tierAlts.map((alt) => alt.engine));
    return routing.engineOptions
      .filter((option) => option.value !== routing.engine && !listedEngines.has(option.value))
      .map((option) => ({
        option,
        usage: usageSummaryForEngine(option.value, routing.usageSnapshots, now),
      }));
  }, [
    now,
    routing.engine,
    routing.engineOptions,
    routing.hostId,
    routing.usageSnapshots,
    tierAlts,
  ]);

  const hasProfiles = switchableProfiles.length > 0;
  const hasTierAlts = tierAlts.length > 0;
  const hasOtherEngines = otherEngines.length > 0;

  return (
    <DropdownMenu open={open} onOpenChange={handleOpenChange}>
      <MenuTrigger label="Switch to…" variant={variant} size={size} fit disabled={disabled} />
      <DropdownMenuContent align={align} side={side}>
        {switchableProfiles.map((profile) => (
          <MenuItem
            key={profile.id ?? "__local__"}
            icon={<TagDot color={profile.tone} label={profile.label} />}
            label={profile.label}
            count={
              <Text bare size="caption" tone="muted">
                {profile.signedOut ? "Signed out" : "Account"}
              </Text>
            }
            onSelect={() => {
              if (!routing.engine) return;
              void routing.switchAndRetry(
                {
                  engine: routing.engine,
                  profileId: profile.id,
                  profileLabel: profile.label,
                },
                prompt,
              );
            }}
          />
        ))}
        {hasProfiles && (hasTierAlts || hasOtherEngines) ? <MenuSeparator /> : null}
        {tierAlts.map((alt) => (
          <MenuItem
            key={`${alt.engine}:${alt.modelId}`}
            icon={<AgentLogo agent={alt.engine} />}
            label={`${alt.engineLabel}, ${alt.modelLabel}`}
            count={
              <Text bare size="caption" tone={alt.limited ? "danger" : "muted"}>
                {alt.limited ? "Limit reached" : alt.tierName}
              </Text>
            }
            onSelect={() =>
              void routing.switchAndRetry(
                {
                  engine: alt.engine,
                  model: alt.modelId,
                  effort: alt.effort,
                },
                prompt,
              )
            }
          />
        ))}
        {hasTierAlts && hasOtherEngines ? <MenuSeparator /> : null}
        {otherEngines.map(({ option, usage }) => (
          <MenuItem
            key={option.value}
            icon={<AgentLogo agent={option.value} />}
            label={option.label}
            count={
              usage ? (
                <Text
                  bare
                  size="caption"
                  tone={usage.limited ? "danger" : "muted"}
                  className="tabular-nums"
                >
                  {usage.label}
                </Text>
              ) : undefined
            }
            onSelect={() => void routing.switchAndRetry({ engine: option.value }, prompt)}
          />
        ))}
        {(hasProfiles || hasTierAlts || hasOtherEngines) && routing.openModelPicker ? (
          <MenuSeparator />
        ) : null}
        {routing.openModelPicker ? (
          <MenuItem icon={Cpu} label="Choose model…" onSelect={() => routing.openModelPicker?.()} />
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * Shared "Wait until reset" button or duration picker (up to 7 days) + per-chat "Wait it out here"
 * toggle for rate-limited failed turns (CHAT-06 / CHAT-07).
 */
export function WaitForResetControl({
  routing,
  prompt,
  reason,
  failedRunId,
  resetAtMs,
  resetWithinCap,
  size = "md",
  disabled = false,
}: {
  routing: AgentRoutingContextValue;
  prompt: string;
  reason: string;
  failedRunId?: string;
  resetAtMs: number | null;
  resetWithinCap: boolean;
  size?: "sm" | "md";
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [now, setNow] = useState(Date.now);

  if (resetAtMs !== null && resetWithinCap) {
    return (
      <Button
        size={size}
        variant="secondary"
        icon={Clock}
        disabled={disabled}
        onClick={() =>
          void routing.startWaitForReset({
            resetAtMs,
            prompt,
            reason,
            failedRunId,
          })
        }
      >
        Wait until {formatResetClockTime(resetAtMs, now)}
      </Button>
    );
  }

  return (
    <DropdownMenu
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) setNow(Date.now());
      }}
    >
      <MenuTrigger
        label="Wait until reset"
        icon={Clock}
        variant="secondary"
        size={size}
        fit
        disabled={disabled}
      />
      <DropdownMenuContent align="start">
        {resetAtMs !== null ? (
          <>
            <MenuItem
              icon={Clock}
              label={`Wait until ${formatResetClockTime(resetAtMs, now)}`}
              onSelect={() =>
                void routing.startWaitForReset({
                  resetAtMs,
                  prompt,
                  reason,
                  failedRunId,
                })
              }
            />
            <MenuSeparator />
          </>
        ) : null}
        {MANUAL_WAIT_PRESETS.map((preset) => (
          <MenuItem
            key={preset.ms}
            label={`Wait ${preset.label}`}
            onSelect={() =>
              void routing.startWaitForReset({
                resetAtMs: Date.now() + preset.ms,
                prompt,
                reason,
                failedRunId,
              })
            }
          />
        ))}
        <MenuSeparator />
        <MenuCheckItem
          label="Wait it out here for this chat"
          checked={routing.waitItOutHere}
          onCheckedChange={routing.setWaitItOutHere}
        />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
