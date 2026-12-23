import { useCallback, useEffect, useRef, useState } from "react";
import {
  MenuCheckItem,
  glyphSize,
  Mark,
  StatusBarUsageArea,
  type UsageDisplay,
  type UsageProvider,
} from "@misty/ui";
import {
  cachedUsageLimits,
  checkCliUsage,
  usageLimits,
  type CheckableProvider,
  windowLength,
  type LimitProviderId,
  type LimitWindow,
  type ProviderLimits,
} from "@/features/engine-config/usage";
import { useShortcutHandler } from "@/features/shortcuts";
import { openSettings } from "@/features/settings";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { lazyPart } from "@/shared/lib/LazyPart";
import { useNavigationOwner } from "./shell_modes";

const RunUsageDashboard = lazyPart(() =>
  import("./RunUsageDashboard").then((m) => m.RunUsageDashboard),
);

const LIVE_REFRESH_MS = 5 * 60_000;
const liveProviders = ["claude", "codex"] as const;
type LiveProvider = (typeof liveProviders)[number];

const providerNames = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  grok: "Grok",
} as const;
const providerIds = Object.keys(providerNames) as LimitProviderId[];
const checks = {
  grok: "grok usage --json",
  agy: "agy usage --output-format json",
} as const;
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

function label(window: LimitWindow) {
  if (window.label) return window.label;
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  if (window.kind === "weekly") return "Weekly";
  return window.kind === "session" ? "Session" : "Other";
}

const errors = {
  signedOut: "Sign in to the CLI to see usage.",
  notInstalled: "This CLI is not installed.",
  offline: "Could not reach the provider. Check your connection or proxy settings.",
  error: "The CLI could not report usage.",
  unsupported: "Update this CLI to a version with a usage command.",
  noQuota: "The CLI reported no active quota windows.",
};

function providerRow(
  id: LimitProviderId,
  snapshot: ProviderLimits | undefined,
  onCheck: (provider: CheckableProvider) => void,
): UsageProvider {
  const check =
    snapshot && (id === "grok" || id === "agy")
      ? {
          explanation: `Run ${checks[id]} on this computer? The CLI may contact ${providerNames[id]} using your current sign-in. No prompt will be sent.`,
          onConfirm: () => onCheck(id),
        }
      : undefined;
  const credits = snapshot?.credits;
  const creditsLabel = credits?.unlimited
    ? "Unlimited credits"
    : credits?.hasCredits && credits.balance
      ? `${credits.balance} credits`
      : undefined;
  const details = [snapshot?.usingOverage && "Extra usage is active.", creditsLabel]
    .filter(Boolean)
    .join(" ");
  const status = snapshot?.status ?? "noData";
  return {
    id,
    check,
    icon: <Mark of={`engine:${id}`} size={glyphSize.compact} />,
    label: providerNames[id],
    plan: snapshot?.plan,
    creditsLabel,
    fetchedAt: snapshot?.fetchedAt,
    error:
      status === "ok" || status === "noData"
        ? undefined
        : snapshot?.error?.trim() || errors[status],
    note:
      status === "noData"
        ? check
          ? "Select this provider to check usage with your local CLI."
          : `Waiting for a local ${providerNames[id]} usage report.`
        : details || undefined,
    windows: (snapshot?.windows ?? []).map((window) => ({
      id: window.id,
      label: label(window),
      usedPercent: window.usedPercent,
      resetsAt: window.resetsAt,
      blocked: window.status === "rejected",
    })),
  };
}

function LocalUsage({ owner }: { owner: string }) {
  const [dashboard, setDashboard] = useState(false);
  useShortcutHandler("usage.open", () => setDashboard(true), !dashboard);
  const choice = preferences.useEntry(owner) ?? defaults;
  const [snapshots, setSnapshots] = useState<ProviderLimits[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const reading = useRef(false);
  const running = useRef(false);
  const sequence = useRef(0);
  // A failed live read must not be replaced with a stale "ok" snapshot on focus.
  const lastLive = useRef<Partial<Record<LiveProvider, { at: number; row: ProviderLimits }>>>({});
  const check = async (id: CheckableProvider) => {
    if (running.current) return;
    running.current = true;
    ++sequence.current;
    setBusy(true);
    setError(undefined);
    try {
      const row = await checkCliUsage(id, true);
      if (row.id !== id) throw new Error("Usage report mismatch.");
      setSnapshots((current) => current.map((previous) => (previous.id === id ? row : previous)));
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
          setSnapshots((current) =>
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
        setSnapshots(
          result.providers.map((row) =>
            row.id === "claude" || row.id === "codex" ? (resolved.get(row.id) ?? row) : row,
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
    [owner],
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
        onManage={() => openSettings("engines-clis")}
      />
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
          icon={<Mark of={`engine:${id}`} size={glyphSize.compact} />}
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
