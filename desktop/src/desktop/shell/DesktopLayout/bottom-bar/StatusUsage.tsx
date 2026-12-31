import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { RotateCcw } from "lucide-react";
import {
  AgentLogo,
  Button,
  Mark,
  MenuCheckItem,
  StatusBarUsageArea,
  Tooltip,
  glyphSize,
  notify,
  useConfirmDelete,
  type UsageDisplay,
  type UsageProvider,
} from "@misty-ui/desktop";
import {
  canCheck,
  checkExplanation,
  earliestAvailableResetCredit,
  formatSavedResets,
  limitProviderIds as providerIds,
  limitProviderNames as providerNames,
  providerUsage,
  type ResetCredit,
} from "@misty/work/usage/providerUsage";
import {
  cachedUsageLimits,
  checkCliUsage,
  usageLimits,
  type CheckableProvider,
  type LimitProviderId,
  type ProviderLimits,
} from "@/features/engine-config/usage";
import { useShortcutHandler } from "@/features/shortcuts";
import { openSettings } from "@/features/settings";
import { codexUseReset } from "@/native/codexReset";
import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import { openHubSection } from "@/shared/lib/hubRoute";
import { lazyPart } from "@/shared/lib/LazyPart";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/navbar/shellModes";

const RunUsageDashboard = lazyPart(() =>
  import("@/desktop/shell/DesktopLayout/usage/RunUsageDashboard").then((m) => m.RunUsageDashboard),
);

const LIVE_REFRESH_MS = 5 * 60_000;
const liveProviders = [
  "claude",
  "codex",
  "cursor",
  "kimi",
  "kilo",
  "openrouter",
  "opencode",
  "huggingface",
] as const;
type LiveProvider = (typeof liveProviders)[number];
const liveProviderSet = new Set<string>(liveProviders);
const isLiveProvider = (id: string): id is LiveProvider => liveProviderSet.has(id);

const localSnapshotListeners = new Set<() => void>();
const localRowUpdateListeners = new Set<(row: ProviderLimits) => void>();
let localSnapshotsCache: ProviderLimits[] = [];
let localSnapshotsLoaded = false;

function publishLocalSnapshots(next: ProviderLimits[]) {
  localSnapshotsCache = next;
  localSnapshotsLoaded = true;
  for (const listener of localSnapshotListeners) listener();
}

/** Pushes an updated local provider snapshot (e.g. after redeeming a Codex reset) to all usage surfaces. */
export function updateLocalUsageSnapshot(row: ProviderLimits) {
  const exists = localSnapshotsCache.some((item) => item.id === row.id);
  publishLocalSnapshots(
    exists
      ? localSnapshotsCache.map((item) => (item.id === row.id ? row : item))
      : [...localSnapshotsCache, row],
  );
  for (const listener of localRowUpdateListeners) listener(row);
}

/** Reactive read of this computer's latest local usage snapshots for inline notices such as LowUsageBanner. */
export function useLocalUsageSnapshots(): { snapshots: ProviderLimits[]; loaded: boolean } {
  const snapshots = useSyncExternalStore(
    (listener) => {
      localSnapshotListeners.add(listener);
      return () => localSnapshotListeners.delete(listener);
    },
    () => localSnapshotsCache,
    () => localSnapshotsCache,
  );
  return { snapshots, loaded: localSnapshotsLoaded };
}

/** Draws the official mark for each usage provider (engine logo or brand mark for API gateways). */
export function engineIcon(id: string, size: number | string = glyphSize.compact) {
  if (id === "openrouter" || id === "huggingface") {
    return <Mark of={id} size={size} />;
  }
  return <AgentLogo agent={id} size={size} />;
}

type Preferences = { display: UsageDisplay; hidden: string[]; showMeters?: boolean };
const defaults: Preferences = { display: "used", hidden: [] };
const preferences = createDeviceSettingMap<Preferences>({
  scope: "shell.status-usage.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object") return undefined;
    const value = raw as Partial<Preferences>;
    return {
      showMeters: value.showMeters === true,
      display: value.display === "remaining" ? "remaining" : "used",
      hidden: Array.isArray(value.hidden)
        ? value.hidden.filter((id) => Object.hasOwn(providerNames, id))
        : [],
    };
  },
});

function codexResetTooltip(count: number, nextCredit: ResetCredit | undefined): string {
  const base = `${formatSavedResets(count)} for Codex`;
  if (nextCredit?.expiresAt) {
    return `${base}, next expires ${new Date(nextCredit.expiresAt).toLocaleDateString()}`;
  }
  return `${base}, click to reset an active Codex limit`;
}

function providerRow(
  id: LimitProviderId,
  snapshot: ProviderLimits | undefined,
  onCheck: (provider: CheckableProvider) => void,
): UsageProvider {
  return {
    ...providerUsage(id, snapshot),
    icon: engineIcon(id, glyphSize.compact),
    check:
      snapshot && canCheck(id)
        ? { explanation: checkExplanation(id), onConfirm: () => onCheck(id) }
        : undefined,
  };
}

function LocalUsage({ owner }: { owner: string }) {
  const [dashboard, setDashboard] = useState(false);
  useShortcutHandler("usage.open", () => setDashboard(true), !dashboard);
  const choice = preferences.useEntry(owner) ?? defaults;
  const [snapshots, setSnapshots] = useState<ProviderLimits[]>([]);
  const [busy, setBusy] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [error, setError] = useState<string>();
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const reading = useRef(false);
  const running = useRef(false);
  const sequence = useRef(0);
  // A failed live read must not be replaced with a stale "ok" snapshot on focus.
  const lastLive = useRef<Partial<Record<LiveProvider, { at: number; row: ProviderLimits }>>>({});

  const applySnapshots = useCallback(
    (updater: ProviderLimits[] | ((current: ProviderLimits[]) => ProviderLimits[])) => {
      setSnapshots((current) => {
        const next = typeof updater === "function" ? updater(current) : updater;
        if (JSON.stringify(current) === JSON.stringify(next)) return current;
        publishLocalSnapshots(next);
        return next;
      });
    },
    [],
  );

  useEffect(() => {
    const onExternalRow = (row: ProviderLimits) => {
      if (isLiveProvider(row.id)) {
        lastLive.current[row.id] = { at: Date.now(), row };
      }
      setSnapshots((current) =>
        current.some((item) => item.id === row.id)
          ? current.map((item) => (item.id === row.id ? row : item))
          : [...current, row],
      );
    };
    localRowUpdateListeners.add(onExternalRow);
    return () => {
      localRowUpdateListeners.delete(onExternalRow);
    };
  }, []);

  const check = async (id: CheckableProvider) => {
    if (running.current) return;
    running.current = true;
    ++sequence.current;
    setBusy(true);
    setError(undefined);
    try {
      const row = await checkCliUsage(id, true);
      if (row.id !== id) throw new Error("Usage report mismatch.");
      applySnapshots((current) =>
        current.some((previous) => previous.id === id)
          ? current.map((previous) => (previous.id === id ? row : previous))
          : [...current, row],
      );
    } catch (reason) {
      const detail =
        typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "";
      setError(detail || `Unable to check ${providerNames[id]} usage.`);
    } finally {
      running.current = false;
      setBusy(false);
    }
  };

  const load = useCallback(
    async (manual = false) => {
      if (reading.current || running.current) return;
      const request = ++sequence.current;
      reading.current = true;
      if (manual) setBusy(true);
      try {
        const result = await cachedUsageLimits();
        if (request !== sequence.current) return;
        const hidden = preferences.get(owner)?.hidden ?? [];
        const now = Date.now();
        const resolved = new Map<LiveProvider, ProviderLimits>();
        const toFetch: LiveProvider[] = [];
        const fallbacks = new Map<LiveProvider, ProviderLimits>();
        for (const id of liveProviders) {
          const cached = result.providers.find((row) => row.id === id);
          if (!cached) continue;
          const previous = lastLive.current[id];
          const fallback =
            previous && previous.at >= (cached.fetchedAt ?? 0) ? previous.row : cached;
          fallbacks.set(id, fallback);
          if (!hidden.includes(id)) {
            const since = Math.max(cached.fetchedAt ?? 0, previous?.at ?? 0);
            if (manual || now < since || now - since >= LIVE_REFRESH_MS) {
              toFetch.push(id);
            } else {
              resolved.set(id, fallback);
            }
          } else {
            resolved.set(id, cached);
          }
        }
        if (toFetch.length > 0) {
          // Keep the other providers usable while live usage reads are in flight.
          applySnapshots((current) =>
            result.providers.map((row) => {
              if (toFetch.includes(row.id as LiveProvider)) {
                return current.find((item) => item.id === row.id) ?? row;
              }
              return row;
            }),
          );
          setBusy(true);
          try {
            const live = await usageLimits({ providers: toFetch, refresh: manual });
            if (request !== sequence.current) return;
            for (const id of toFetch) {
              const fallback = fallbacks.get(id)!;
              const found = live.providers.find((row) => row.id === id);
              const next: ProviderLimits = found ?? { ...fallback, status: "error", error: null };
              resolved.set(id, next);
              lastLive.current[id] = { at: now, row: next };
            }
          } catch {
            if (request !== sequence.current) return;
            for (const id of toFetch) {
              const fallback = fallbacks.get(id)!;
              const next: ProviderLimits = { ...fallback, status: "error", error: null };
              resolved.set(id, next);
              lastLive.current[id] = { at: now, row: next };
            }
          }
        }
        applySnapshots(
          result.providers.map((row) =>
            isLiveProvider(row.id) ? (resolved.get(row.id) ?? row) : row,
          ),
        );
        setError(undefined);
      } catch {
        if (request !== sequence.current) return;
        setError("Could not read local usage. Refresh to try again.");
      } finally {
        reading.current = false;
        if (request === sequence.current) setBusy(false);
      }
    },
    [applySnapshots, owner],
  );
  useEffect(() => {
    const read = () => {
      if (!document.hidden) void load();
    };
    read();
    const timer = window.setInterval(read, 30_000);
    document.addEventListener("visibilitychange", read);
    window.addEventListener("focus", read);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", read);
      window.removeEventListener("focus", read);
    };
  }, [load]);

  const codexSnapshot = snapshots.find((row) => row.id === "codex");
  const savedResetCount = Math.max(0, codexSnapshot?.resetCredits?.availableCount ?? 0);
  const nextResetCredit = earliestAvailableResetCredit(codexSnapshot?.resetCredits);

  const handleUseCodexReset = () => {
    if (resetting || savedResetCount <= 0) return;
    const expiryNote = nextResetCredit?.expiresAt
      ? ` The earliest reset expires on ${new Date(nextResetCredit.expiresAt).toLocaleDateString()}.`
      : "";
    void confirm({
      title: "Use a saved Codex reset?",
      what: `You have ${formatSavedResets(savedResetCount)}. This redeems the reset that expires first on your active Codex usage limit.${expiryNote} Once used, it can't be undone.`,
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

  const providers = providerIds.map((id) =>
    providerRow(
      id,
      snapshots.find((row) => row.id === id),
      check,
    ),
  );
  const hasProxyError = snapshots.some(
    (row) =>
      (row.status === "offline" || row.status === "error") && /\bproxy\b/i.test(row.error ?? ""),
  );
  return (
    <>
      <StatusBarUsageArea
        providers={providers}
        onDashboard={() => setDashboard(true)}
        onNetworkSettings={hasProxyError ? () => openSettings("network") : undefined}
        display={choice.display}
        showMeters={choice.showMeters}
        hidden={choice.hidden}
        onDisplayChange={(display) =>
          preferences.set(owner, (current) => ({ ...(current ?? defaults), display }))
        }
        onHiddenChange={(hidden) =>
          preferences.set(owner, (current) => ({ ...(current ?? defaults), hidden }))
        }
        busy={busy}
        error={error}
        onRefresh={() => void load(true)}
        onManage={() => openHubSection("engines-clis")}
      />
      {savedResetCount > 0 ? (
        <Tooltip content={codexResetTooltip(savedResetCount, nextResetCredit)}>
          <Button
            variant="quiet"
            size="sm"
            icon={RotateCcw}
            disabled={resetting}
            onClick={handleUseCodexReset}
          >
            Use reset
          </Button>
        </Tooltip>
      ) : null}
      {confirmDialog}
      {dashboard && (
        <RunUsageDashboard
          providers={providers}
          display={choice.display}
          onClose={() => setDashboard(false)}
          refreshLimits={() => void load(true)}
          error={error}
          busy={busy}
        />
      )}
    </>
  );
}

export function StatusUsage() {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  return <LocalUsage key={owner} owner={owner} />;
}

// Read the same profile preferences as the roster. A right-click should work
// even when the current width leaves room for only the usage button.
export function UsageVisibilityOptions() {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const { hidden, showMeters } = preferences.useEntry(owner) ?? defaults;
  return (
    <>
      <MenuCheckItem
        label="Show usage meters"
        checked={!!showMeters}
        onCheckedChange={(on) =>
          preferences.set(owner, (previous) => ({ ...(previous ?? defaults), showMeters: on }))
        }
      />
      {providerIds.map((id) => (
        <MenuCheckItem
          key={id}
          icon={engineIcon(id, glyphSize.compact)}
          label={providerNames[id] + " usage"}
          checked={!hidden.includes(id)}
          onCheckedChange={(on) =>
            preferences.set(owner, (previous) => {
              const current = previous ?? defaults;
              return {
                ...current,
                hidden: on
                  ? current.hidden.filter((key) => key !== id)
                  : [...new Set([...current.hidden, id])],
              };
            })
          }
        />
      ))}
    </>
  );
}
