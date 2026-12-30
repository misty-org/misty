import type { ServerRequest } from "@misty/work/conversation/conversations_api";
import {
  DEFAULT_DESKTOP_SEVERITIES,
  deleteHostNotificationPreferences,
  fetchNotificationPreferences,
  noticeKindOf,
  noticeKindOn,
  normalizeSeverityMap,
  resolveHostSeverities,
  saveNotificationPreferences,
  type NotificationSeverity,
  type SeverityToggleMap,
} from "@misty/work/notices/phone_notices";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";

export interface DesktopNotificationPreferences {
  /** Alert toggles for this computer and the default fallback when a host has no override. */
  local: SeverityToggleMap;
  /** Per-host severity overrides keyed by paired computer device_id. */
  byHost: Record<string, SeverityToggleMap>;
}

const defaults: DesktopNotificationPreferences = {
  local: { ...DEFAULT_DESKTOP_SEVERITIES },
  byHost: {},
};

export const useNotificationPreferences = createDeviceSetting<DesktopNotificationPreferences>({
  scope: "notification-preferences",
  defaults,
  normalize(stored) {
    if (!stored || typeof stored !== "object") return { local: { ...defaults.local }, byHost: {} };
    const raw = stored as Partial<DesktopNotificationPreferences>;
    const local = normalizeSeverityMap(raw.local, DEFAULT_DESKTOP_SEVERITIES);
    const byHost: Record<string, SeverityToggleMap> = {};
    if (raw.byHost && typeof raw.byHost === "object") {
      for (const [hostId, entry] of Object.entries(raw.byHost)) {
        if (hostId) byHost[hostId] = normalizeSeverityMap(entry, local);
      }
    }
    return { local, byHost };
  },
});

export function severitiesForHost(
  prefs: DesktopNotificationPreferences,
  hostDeviceId?: string,
): SeverityToggleMap {
  return resolveHostSeverities({ default: prefs.local, hosts: prefs.byHost }, hostDeviceId);
}

/** Whether the severity's kind is on for alerts on this computer (or the named host). */
export function severityEnabledForHost(
  severity: NotificationSeverity,
  hostDeviceId?: string,
): boolean {
  const prefs = useNotificationPreferences.getState().value;
  return noticeKindOn(severitiesForHost(prefs, hostDeviceId), noticeKindOf(severity));
}

/** Whether a live desktop alert/chime should interrupt for this severity right now. */
export function shouldAlertDesktop(severity: NotificationSeverity, hostDeviceId?: string): boolean {
  if (useDoNotDisturb.getState().value) return false;
  return severityEnabledForHost(severity, hostDeviceId);
}

/** Pulls synced per-host notification preferences from the server into local device settings. */
export async function syncNotificationPreferencesFromServer(
  request: ServerRequest,
  currentDeviceId?: string,
): Promise<void> {
  try {
    const remote = await fetchNotificationPreferences(request, DEFAULT_DESKTOP_SEVERITIES);
    const reconciledLocal =
      (currentDeviceId ? remote.hosts[currentDeviceId] : undefined) ?? remote.default;
    useNotificationPreferences.getState().set((current) => ({
      local: reconciledLocal ?? current.local,
      byHost: { ...current.byHost, ...remote.hosts },
    }));
  } catch {
    // Offline or unauthenticated: local device preferences remain authoritative.
  }
}

/** Persists a host's severity map to the server (empty hostDeviceId saves the account default). */
export async function pushHostNotificationPreferencesToServer(
  request: ServerRequest,
  hostDeviceId: string,
  severities: SeverityToggleMap,
): Promise<void> {
  try {
    await saveNotificationPreferences(request, hostDeviceId, severities);
  } catch {
    // Keep local choice even if server sync fails transiently.
  }
}

/** Removes a host-specific override on the server so it falls back to defaults. */
export async function resetHostNotificationPreferencesOnServer(
  request: ServerRequest,
  hostDeviceId: string,
): Promise<void> {
  if (!hostDeviceId) return;
  try {
    await deleteHostNotificationPreferences(request, hostDeviceId);
  } catch {
    // Keep local reset even if server sync fails transiently.
  }
}
