import { useCallback, useEffect, useMemo, useState } from "react";
import { Cpu, RotateCcw, Settings, X } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  Surface,
  Text,
  Tooltip,
  glyphSize,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { resetLabel } from "@misty-ui/shared/usage";
import {
  LOW_USAGE_THRESHOLD_PERCENT,
  earliestAvailableResetCredit,
  evaluateLowUsage,
  formatSavedResets,
  limitProviderForEngine,
  windowLabel,
  type ProviderLimits,
} from "@misty/agent-kit/usage/providerUsage";
import type { TerminalAgentId } from "@features/agents";
import { useComposerChoices } from "@features/agents/composerControls";
import {
  channelsAPI,
  type ChannelView,
  type EngineChannels,
} from "@features/agents/engine-config/channels";
import { PSEUDO_DISABLED, PSEUDO_LOCAL } from "@features/agents/engine-config/channels";
import { cachedUsageLimits } from "@features/agents/engine-config/usage";
import {
  accountProfilesAPI,
  notifyAccountProfilesChanged,
  type AccountProfileView,
} from "@api/native/accountProfiles";
import { codexUseReset } from "@api/native/codexReset";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { openHubSection } from "@shared/lib/hubRoute";
import {
  updateLocalUsageSnapshot,
  useLocalUsageSnapshots,
} from "@features/agents/usage/localUsageSnapshots";
import { engineIcon } from "@features/agents/usage/UsageProviderIcon";
import { useNavigationOwner } from "@app/shell/shellModes";

const MAX_DISMISSED_KEYS = 40;

type DismissedMap = Record<string, number>;

const dismissedStore = createDeviceSettingMap<DismissedMap>({
  scope: "shell.low-usage-dismissed.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
    const entries: [string, number][] = [];
    for (const [key, value] of Object.entries(raw)) {
      if (typeof key === "string" && typeof value === "number" && Number.isFinite(value)) {
        entries.push([key, value]);
      }
    }
    return Object.fromEntries(entries.slice(-MAX_DISMISSED_KEYS));
  },
});

export interface LowUsageEngineOption {
  value: TerminalAgentId;
  label: string;
}

export interface LowUsageBannerProps {
  /** Account identifier (optional fallback when rendered outside NavigationOwner). */
  account?: string;
  /** Active conversation/thread ID. */
  conversationId?: string;
  /** Active chat engine ID (e.g. "claude", "codex", "cursor", "kimi", "kilo", "opencode"). */
  engine?: TerminalAgentId | string;
  /** Remote host ID if this chat runs on another computer; local limits never stand in for remote ones. */
  hostId?: string;
  /** Installed local engines available to switch to. */
  engineOptions?: readonly LowUsageEngineOption[];
  /** Switches the active chat to another engine. */
  onSelectEngine?: (engine: TerminalAgentId) => void;
  /** Opens the composer model picker to switch model or effort. */
  onOpenModelPicker?: () => void;
  /** Percentage-used threshold at which the low-usage warning surfaces (default 85%, i.e. 15% remaining). */
  thresholdPercent?: number;
}

function channelDisplayName(channel: ChannelView): string {
  const cfg =
    channel.config && typeof channel.config === "object"
      ? (channel.config as Record<string, unknown>)
      : undefined;
  const raw = typeof cfg?.name === "string" ? cfg.name.trim() : "";
  return raw || channel.id;
}

function optionUsageStatus(
  engineId: string,
  snapshots: readonly ProviderLimits[],
  now: number,
): { label: string; rank: number } | null {
  const providerId = limitProviderForEngine(engineId);
  if (!providerId) return null;
  const snapshot = snapshots.find((row) => row.id === providerId);
  if (!snapshot || snapshot.status !== "ok") return null;
  const live = snapshot.windows.filter(
    (w) => Number.isFinite(w.usedPercent) && (w.resetsAt == null || w.resetsAt > now),
  );
  if (!live.length) {
    return snapshot.credits?.balance ? { label: snapshot.credits.balance, rank: 1 } : null;
  }
  const worst = [...live].sort((a, b) => b.usedPercent - a.usedPercent)[0]!;
  if (worst.status === "rejected" || worst.usedPercent >= 100) {
    return { label: "Limit reached", rank: 3 };
  }
  const remaining = Math.max(0, Math.round(100 - worst.usedPercent));
  if (worst.usedPercent >= LOW_USAGE_THRESHOLD_PERCENT) {
    return { label: `${remaining}% left`, rank: 2 };
  }
  return { label: `${remaining}% left`, rank: 0 };
}

/**
 * Surfaces above a chat composer when the active local provider drops below its usage threshold
 * (default >=85% used / <=15% remaining) or hits a limit, with "Switch to…" and Codex saved-reset
 * redemption when available. Dismissals persist per reset window.
 */
export function LowUsageBanner({
  account: accountProp,
  conversationId,
  engine,
  hostId,
  engineOptions = [],
  onSelectEngine,
  onOpenModelPicker,
  thresholdPercent = LOW_USAGE_THRESHOLD_PERCENT,
}: LowUsageBannerProps) {
  const navOwner = useNavigationOwner();
  const resolvedAccount = accountProp ?? navOwner.account;
  const owner = JSON.stringify([resolvedAccount, navOwner.profile]);
  const dismissed = dismissedStore.useEntry(owner);
  const { snapshots: sharedSnapshots, loaded } = useLocalUsageSnapshots();
  const [seededSnapshots, setSeededSnapshots] = useState<ProviderLimits[]>([]);
  const [now, setNow] = useState(Date.now);
  const [channels, setChannels] = useState<EngineChannels | null>(null);
  const [profiles, setProfiles] = useState<AccountProfileView[]>([]);
  const [activeProfileId, setActiveProfileId] = useState<string | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [switchingAccount, setSwitchingAccount] = useState(false);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, []);

  // Seed passively from cached snapshots only if StatusUsage has not populated the store yet.
  useEffect(() => {
    if (hostId || loaded) return;
    let active = true;
    void cachedUsageLimits()
      .then((result) => {
        if (active) setSeededSnapshots(result.providers);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [hostId, loaded]);

  const snapshots = loaded ? sharedSnapshots : seededSnapshots;
  const providerId = limitProviderForEngine(engine);
  const snapshot = useMemo(
    () => (providerId ? snapshots.find((row) => row.id === providerId) : undefined),
    [providerId, snapshots],
  );
  const alert = useMemo(
    () => evaluateLowUsage(snapshot, now, thresholdPercent),
    [now, snapshot, thresholdPercent],
  );

  useEffect(() => {
    if (!menuOpen || !engine || hostId) return;
    let active = true;
    void channelsAPI
      .list()
      .then((list) => {
        if (!active) return;
        const found = list.find((section) => section.engine === engine) ?? null;
        setChannels(found);
      })
      .catch(() => {
        if (active) setChannels(null);
      });
    if (conversationId) {
      void Promise.all([
        accountProfilesAPI.list(engine).catch(() => [] as AccountProfileView[]),
        accountProfilesAPI
          .getChatProfile(resolvedAccount, conversationId, engine)
          .catch(() => null),
      ]).then(([list, current]) => {
        if (!active) return;
        setProfiles(list.filter((entry) => entry.enabled));
        setActiveProfileId(current);
      });
    } else {
      setProfiles([]);
      setActiveProfileId(null);
    }
    return () => {
      active = false;
    };
  }, [conversationId, engine, hostId, menuOpen, resolvedAccount]);

  const switchableProfiles = useMemo(() => {
    if (!conversationId || profiles.length === 0) return [];
    const out: { id: string | null; label: string; detail?: string }[] = [];
    if (activeProfileId !== null) {
      out.push({ id: null, label: "Default sign-in", detail: "Account" });
    }
    for (const profile of profiles) {
      if (profile.id === activeProfileId) continue;
      out.push({
        id: profile.id,
        label: profile.name,
        detail: profile.signedIn === false ? "Sign in needed" : "Account",
      });
    }
    return out;
  }, [activeProfileId, conversationId, profiles]);

  const switchableEngines = useMemo(() => {
    return engineOptions
      .filter((opt) => opt.value !== engine)
      .map((opt) => ({
        option: opt,
        usage: optionUsageStatus(opt.value, snapshots, now),
      }))
      .sort((a, b) => (a.usage?.rank ?? 1) - (b.usage?.rank ?? 1));
  }, [engine, engineOptions, now, snapshots]);

  const switchableChannels = useMemo(() => {
    if (!channels || !channels.enabled) return [];
    const activeId = channels.current || PSEUDO_LOCAL;
    const out: { id: string; label: string }[] = [];
    if (activeId !== PSEUDO_LOCAL) {
      out.push({ id: PSEUDO_LOCAL, label: "CLI default sign-in" });
    }
    for (const ch of channels.channels) {
      if (ch.id === PSEUDO_DISABLED || ch.id === activeId) continue;
      out.push({ id: ch.id, label: channelDisplayName(ch) });
    }
    return out;
  }, [channels]);

  const handleDismiss = useCallback(() => {
    if (!alert) return;
    const key = alert.resetKey;
    dismissedStore.set(owner, (current) => {
      const next: DismissedMap = { ...(current ?? {}), [key]: Date.now() };
      const trimmed = Object.entries(next).slice(-MAX_DISMISSED_KEYS);
      return Object.fromEntries(trimmed);
    });
  }, [alert, owner]);

  const handleSwitchProfile = useCallback(
    async (profileId: string | null, label: string) => {
      if (!engine || !conversationId || switchingAccount) return;
      setSwitchingAccount(true);
      try {
        const cleaned = profileId?.trim() || null;
        await accountProfilesAPI.setChatProfile(resolvedAccount, conversationId, engine, cleaned);
        setActiveProfileId(cleaned);
        const choicesState = useComposerChoices.getState();
        const prevMap = choicesState.byConversation[conversationId]?.profileByEngine ?? {};
        const nextMap = { ...prevMap };
        if (cleaned) nextMap[engine] = cleaned;
        else delete nextMap[engine];
        choicesState.choose(resolvedAccount, conversationId, {
          profileId: cleaned ?? "",
          profileByEngine: nextMap,
        });
        notifyAccountProfilesChanged();
        notify({ message: `Switched ${alert?.providerName ?? engine} account to ${label}.` });
      } catch (reason) {
        const detail =
          typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "";
        notify({ tone: "error", message: detail || "Could not switch account." });
      } finally {
        setSwitchingAccount(false);
      }
    },
    [alert?.providerName, conversationId, engine, resolvedAccount, switchingAccount],
  );

  const handleSwitchChannel = useCallback(
    async (channelId: string, label: string) => {
      if (!engine || switchingAccount) return;
      setSwitchingAccount(true);
      try {
        await channelsAPI.setCurrent(engine, channelId);
        notify({ message: `Switched ${alert?.providerName ?? engine} channel to ${label}.` });
      } catch (reason) {
        const detail =
          typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "";
        notify({ tone: "error", message: detail || "Could not switch channel." });
      } finally {
        setSwitchingAccount(false);
      }
    },
    [alert?.providerName, engine, switchingAccount],
  );

  if (hostId || !alert) return null;
  if (dismissed && Object.hasOwn(dismissed, alert.resetKey)) return null;

  const isLimited = alert.severity === "limited";
  const periodName = windowLabel(alert.window).toLowerCase();
  const headline = isLimited
    ? `${alert.providerName} reached its ${periodName} limit.`
    : `${alert.providerName} is running low (${alert.remainingPercent}% left on ${periodName}).`;

  const nextResetCredit =
    alert.providerId === "codex" ? earliestAvailableResetCredit(snapshot?.resetCredits) : undefined;
  const hasSavedResets = alert.providerId === "codex" && alert.savedResetsCount > 0;

  const sublineParts = [
    alert.window.resetsAt != null ? resetLabel(alert.window.resetsAt, now) : undefined,
    hasSavedResets ? `${formatSavedResets(alert.savedResetsCount)} available` : undefined,
  ].filter(Boolean);

  const handleUseCodexReset = () => {
    if (resetting || !hasSavedResets) return;
    const expiryNote = nextResetCredit?.expiresAt
      ? ` The earliest reset expires on ${new Date(nextResetCredit.expiresAt).toLocaleDateString()}.`
      : "";
    void confirm({
      title: "Use a saved Codex reset?",
      what: `You have ${formatSavedResets(alert.savedResetsCount)}. This redeems the reset that expires first on your active Codex usage limit.${expiryNote} Once used, it can't be undone.`,
      confirmLabel: "Use reset",
      onConfirm: async () => {
        setResetting(true);
        try {
          const result = await codexUseReset({ creditId: nextResetCredit?.id ?? null });
          updateLocalUsageSnapshot(result.limits);
          notify({ message: "Codex usage limit reset." });
        } finally {
          setResetting(false);
        }
      },
    });
  };

  return (
    <>
      <Surface
        tone={isLimited ? "removed" : "faint"}
        edge={isLimited ? "wrong" : "hairline"}
        state={isLimited ? undefined : "waiting"}
        radius="lg"
        role="status"
        aria-live="polite"
        className="mb-2 flex min-w-0 items-center justify-between gap-3 px-3 py-2"
      >
        <div className="flex min-w-0 flex-1 items-center gap-2.5">
          <span className="inline-flex shrink-0 items-center">
            {engineIcon(alert.providerId, glyphSize.compact)}
          </span>
          <div className="grid min-w-0 flex-1 gap-0.5">
            <Text size="meta" weight="medium" tone={isLimited ? "danger" : "default"} wrap>
              {headline}
            </Text>
            {sublineParts.length > 0 ? (
              <Text size="caption" tone="muted" wrap>
                {sublineParts.join(", ")}
              </Text>
            ) : null}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          {hasSavedResets ? (
            <Tooltip
              content={
                nextResetCredit?.expiresAt
                  ? `${formatSavedResets(alert.savedResetsCount)}, next expires ${new Date(nextResetCredit.expiresAt).toLocaleDateString()}`
                  : `${formatSavedResets(alert.savedResetsCount)} available`
              }
            >
              <Button
                variant={isLimited ? "primary" : "secondary"}
                size="sm"
                icon={RotateCcw}
                disabled={resetting}
                onClick={handleUseCodexReset}
              >
                Use reset
              </Button>
            </Tooltip>
          ) : null}

          <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
            <MenuTrigger
              label="Switch to…"
              variant={isLimited && !hasSavedResets ? "primary" : "secondary"}
              size="sm"
              fit
            />
            <DropdownMenuContent align="end">
              {switchableProfiles.map((profile) => (
                <MenuItem
                  key={profile.id ?? "__default__"}
                  label={profile.label}
                  count={
                    profile.detail ? (
                      <Text size="caption" tone="muted">
                        {profile.detail}
                      </Text>
                    ) : undefined
                  }
                  disabled={switchingAccount}
                  onSelect={() => void handleSwitchProfile(profile.id, profile.label)}
                />
              ))}
              {switchableProfiles.length > 0 && switchableEngines.length > 0 ? (
                <MenuSeparator />
              ) : null}
              {switchableEngines.map(({ option, usage }) => (
                <MenuItem
                  key={option.value}
                  icon={engineIcon(option.value, glyphSize.compact)}
                  label={option.label}
                  count={
                    usage ? (
                      <Text
                        size="caption"
                        tone={usage.rank >= 3 ? "danger" : "muted"}
                        className="tabular-nums"
                      >
                        {usage.label}
                      </Text>
                    ) : undefined
                  }
                  disabled={!onSelectEngine}
                  onSelect={() => onSelectEngine?.(option.value)}
                />
              ))}
              {switchableChannels.length > 0 &&
              (switchableEngines.length > 0 || switchableProfiles.length > 0) ? (
                <MenuSeparator />
              ) : null}
              {switchableChannels.map((ch) => (
                <MenuItem
                  key={ch.id}
                  label={ch.label}
                  count={
                    <Text size="caption" tone="muted">
                      Channel
                    </Text>
                  }
                  disabled={switchingAccount}
                  onSelect={() => void handleSwitchChannel(ch.id, ch.label)}
                />
              ))}
              {(switchableProfiles.length > 0 ||
                switchableEngines.length > 0 ||
                switchableChannels.length > 0) &&
              onOpenModelPicker ? (
                <MenuSeparator />
              ) : null}
              {onOpenModelPicker ? (
                <MenuItem icon={Cpu} label="Choose model…" onSelect={onOpenModelPicker} />
              ) : null}
              {switchableProfiles.length > 0 ||
              switchableEngines.length > 0 ||
              switchableChannels.length > 0 ||
              onOpenModelPicker ? (
                <MenuSeparator />
              ) : null}
              <MenuItem
                icon={Settings}
                label="Manage providers…"
                onSelect={() => openHubSection("engines-clis")}
              />
            </DropdownMenuContent>
          </DropdownMenu>

          <IconButton size="sm" label="Dismiss" onClick={handleDismiss}>
            <X />
          </IconButton>
        </div>
      </Surface>
      {confirmDialog}
    </>
  );
}
