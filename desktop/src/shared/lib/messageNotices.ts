import { notify } from "@misty-ui/desktop";
import {
  categoryNoticeKey,
  channelNoticeKey,
  chatMuteId,
  effectiveNoticeLevel,
  isOverrideMuted,
  isQuietHoursActive,
  noticesMuted,
  sectionNoticeKey,
  spaceNoticeKey,
  withMuted,
  type AccountNotificationPrefsDTO,
  type NoticeOverride,
  type QuietHoursConfig,
  type SpaceNotices,
} from "@misty/work/spaces/messageNotices";
import { createDeviceSetting } from "@/shared/lib/deviceSetting";

export interface NotificationPrefsTransport {
  load(): Promise<AccountNotificationPrefsDTO>;
  save(dto: AccountNotificationPrefsDTO): Promise<AccountNotificationPrefsDTO>;
}

let notificationPrefsTransport: NotificationPrefsTransport | null = null;

export function provideNotificationPrefsTransport(transport: NotificationPrefsTransport): void {
  notificationPrefsTransport = transport;
}

export {
  categoryNoticeKey,
  channelNoticeKey,
  chatMuteId,
  effectiveNoticeLevel,
  isOverrideMuted,
  isQuietHoursActive,
  noticesMuted,
  sectionNoticeKey,
  spaceNoticeKey,
  type NoticeOverride,
  type QuietHoursConfig,
  type SpaceNotices,
};

export const MUTE_DURATIONS = [
  { label: "15 minutes", ms: 15 * 60_000 },
  { label: "1 hour", ms: 60 * 60_000 },
  { label: "3 hours", ms: 3 * 60 * 60_000 },
  { label: "8 hours", ms: 8 * 60 * 60_000 },
  { label: "24 hours", ms: 24 * 60 * 60_000 },
] as const;

export interface MessageNoticePrefs {
  spaces: SpaceNotices;
  sound: boolean;
  badge: boolean;
  muted: string[];
  overrides?: Record<string, NoticeOverride>;
  quietHours?: QuietHoursConfig;
}

const defaultQuietHours = (): QuietHoursConfig => ({
  enabled: false,
  start: "22:00",
  end: "08:00",
  tz: Intl.DateTimeFormat().resolvedOptions().timeZone || "",
});

export const useMessageNotices = createDeviceSetting<MessageNoticePrefs>({
  scope: "message-notices",
  defaults: {
    spaces: "mentions",
    sound: true,
    badge: true,
    muted: [],
    overrides: {},
    quietHours: defaultQuietHours(),
  },
  normalize: (stored) => {
    const value = (
      stored && typeof stored === "object" ? stored : {}
    ) as Partial<MessageNoticePrefs>;
    const rawOverrides =
      value.overrides && typeof value.overrides === "object" ? value.overrides : {};
    const overrides: Record<string, NoticeOverride> = {};
    for (const [k, v] of Object.entries(rawOverrides)) {
      if (!v || typeof v !== "object") continue;
      overrides[k] = {
        ...(v.level === "all" || v.level === "mentions" || v.level === "off"
          ? { level: v.level }
          : {}),
        ...(typeof v.muted_until === "string" ? { muted_until: v.muted_until } : {}),
        ...(v.muted_forever ? { muted_forever: true } : {}),
      };
    }
    const qh = value.quietHours;
    return {
      spaces: value.spaces === "all" || value.spaces === "off" ? value.spaces : "mentions",
      sound: value.sound !== false,
      badge: value.badge !== false,
      muted: Array.isArray(value.muted) ? value.muted.filter((id) => typeof id === "string") : [],
      overrides,
      quietHours: {
        enabled: Boolean(qh?.enabled),
        start: typeof qh?.start === "string" && qh.start ? qh.start : "22:00",
        end: typeof qh?.end === "string" && qh.end ? qh.end : "08:00",
        tz:
          typeof qh?.tz === "string" && qh.tz
            ? qh.tz
            : Intl.DateTimeFormat().resolvedOptions().timeZone || "",
      },
    };
  },
});

function toServerDTO(prefs: MessageNoticePrefs): AccountNotificationPrefsDTO {
  const overrides: Record<string, NoticeOverride> = { ...(prefs.overrides ?? {}) };
  for (const legacyId of prefs.muted) {
    const key = legacyId.includes("/") ? `channel:${legacyId}` : `space:${legacyId}`;
    if (!overrides[key]?.muted_forever && !overrides[key]?.muted_until) {
      overrides[key] = { ...overrides[key], muted_forever: true };
    }
  }
  const qh = prefs.quietHours ?? defaultQuietHours();
  return {
    default_level: prefs.spaces,
    overrides,
    quiet_hours_enabled: qh.enabled,
    quiet_hours_start: qh.start,
    quiet_hours_end: qh.end,
    quiet_hours_tz: qh.tz || Intl.DateTimeFormat().resolvedOptions().timeZone || "",
  };
}

function legacyMutedFromOverrides(overrides: Record<string, NoticeOverride>): string[] {
  const out: string[] = [];
  const now = Date.now();
  for (const [key, ov] of Object.entries(overrides)) {
    if (!isOverrideMuted(ov, now)) continue;
    if (key.startsWith("space:")) out.push(key.slice("space:".length));
    else if (key.startsWith("channel:")) out.push(key.slice("channel:".length));
  }
  return out;
}

export function persistAccountNotificationPrefs(next?: MessageNoticePrefs): void {
  if (!notificationPrefsTransport) return;
  const prefs = next ?? useMessageNotices.getState().value;
  void notificationPrefsTransport.save(toServerDTO(prefs)).catch(() => undefined);
}

export async function syncAccountNotificationPrefs(): Promise<void> {
  if (!notificationPrefsTransport) return;
  try {
    const remote = await notificationPrefsTransport.load();
    if (!remote) return;
    useMessageNotices.getState().set((current) => ({
      ...current,
      spaces:
        remote.default_level === "all" || remote.default_level === "off"
          ? remote.default_level
          : "mentions",
      overrides: remote.overrides ?? {},
      muted: legacyMutedFromOverrides(remote.overrides ?? {}),
      quietHours: {
        enabled: Boolean(remote.quiet_hours_enabled),
        start: remote.quiet_hours_start || "22:00",
        end: remote.quiet_hours_end || "08:00",
        tz:
          remote.quiet_hours_tz ||
          current.quietHours?.tz ||
          Intl.DateTimeFormat().resolvedOptions().timeZone ||
          "",
      },
    }));
  } catch {
    // Offline or unauthenticated; keep local cached preferences.
  }
}

function updateOverride(
  targetKey: string,
  updater: (current: NoticeOverride | undefined) => NoticeOverride | undefined,
  legacyMuteId?: string,
): NoticeOverride | undefined {
  let previous: NoticeOverride | undefined;
  let updatedPrefs: MessageNoticePrefs | undefined;
  useMessageNotices.getState().set((current) => {
    const currentOverrides = current.overrides ?? {};
    previous = currentOverrides[targetKey];
    const nextOverride = updater(previous);
    const nextOverrides = { ...currentOverrides };
    if (
      !nextOverride ||
      (!nextOverride.level && !nextOverride.muted_forever && !nextOverride.muted_until)
    ) {
      delete nextOverrides[targetKey];
    } else {
      nextOverrides[targetKey] = nextOverride;
    }
    const isNowMuted = isOverrideMuted(nextOverride);
    const nextMuted = legacyMuteId
      ? withMuted(current.muted, legacyMuteId, isNowMuted)
      : current.muted;
    updatedPrefs = { ...current, overrides: nextOverrides, muted: nextMuted };
    return updatedPrefs;
  });
  if (updatedPrefs) persistAccountNotificationPrefs(updatedPrefs);
  return previous;
}

export function setMuted(muteId: string, muted: boolean): void {
  const targetKey = muteId.includes("/") ? `channel:${muteId}` : `space:${muteId}`;
  updateOverride(
    targetKey,
    (current) =>
      muted
        ? { ...current, muted_forever: true, muted_until: null }
        : current?.level
          ? { level: current.level }
          : undefined,
    muteId,
  );
}

export function setMutedWithNotice(
  muteId: string,
  muted: boolean,
  what: string,
  durationMs?: number,
  durationLabel?: string,
): void {
  const targetKey = muteId.includes("/") ? `channel:${muteId}` : `space:${muteId}`;
  const until = muted && durationMs ? new Date(Date.now() + durationMs).toISOString() : null;
  const previous = updateOverride(
    targetKey,
    (current) =>
      muted
        ? until
          ? { ...current, muted_forever: false, muted_until: until }
          : { ...current, muted_forever: true, muted_until: null }
        : current?.level
          ? { level: current.level }
          : undefined,
    muteId,
  );
  notify({
    id: `mute-${muteId}`,
    message: muted
      ? durationLabel
        ? `Muted ${what} for ${durationLabel}`
        : `Notifications off for ${what}`
      : `Notifications on for ${what}`,
    action: {
      label: "Undo",
      onSelect: () => {
        updateOverride(targetKey, () => previous, muteId);
      },
    },
  });
}

export function setTargetMuted(
  targetKey: string,
  muted: boolean,
  what: string,
  durationMs?: number,
  durationLabel?: string,
): void {
  const legacyId = targetKey.startsWith("space:")
    ? targetKey.slice("space:".length)
    : targetKey.startsWith("channel:")
      ? targetKey.slice("channel:".length)
      : undefined;
  const until = muted && durationMs ? new Date(Date.now() + durationMs).toISOString() : null;
  const previous = updateOverride(
    targetKey,
    (current) =>
      muted
        ? until
          ? { ...current, muted_forever: false, muted_until: until }
          : { ...current, muted_forever: true, muted_until: null }
        : current?.level
          ? { level: current.level }
          : undefined,
    legacyId,
  );
  notify({
    id: `mute-${targetKey}`,
    message: muted
      ? durationLabel
        ? `Muted ${what} for ${durationLabel}`
        : `Muted ${what}`
      : `Unmuted ${what}`,
    action: {
      label: "Undo",
      onSelect: () => {
        updateOverride(targetKey, () => previous, legacyId);
      },
    },
  });
}

export function setTargetNoticeLevel(
  targetKey: string,
  level: SpaceNotices | "default",
  what: string,
): void {
  const legacyId = targetKey.startsWith("space:")
    ? targetKey.slice("space:".length)
    : targetKey.startsWith("channel:")
      ? targetKey.slice("channel:".length)
      : undefined;
  const previous = updateOverride(
    targetKey,
    (current) => {
      if (level === "default") {
        if (!current?.muted_forever && !current?.muted_until) return undefined;
        return { muted_forever: current.muted_forever, muted_until: current.muted_until };
      }
      return { ...current, level };
    },
    legacyId,
  );
  const label =
    level === "default"
      ? "default"
      : level === "all"
        ? "all messages"
        : level === "mentions"
          ? "mentions only"
          : "nothing";
  notify({
    id: `notice-level-${targetKey}`,
    message: `Notifications for ${what}: ${label}`,
    action: {
      label: "Undo",
      onSelect: () => {
        updateOverride(targetKey, () => previous, legacyId);
      },
    },
  });
}

export function setQuietHours(patch: Partial<QuietHoursConfig>): void {
  let nextPrefs: MessageNoticePrefs | undefined;
  useMessageNotices.getState().set((current) => {
    nextPrefs = {
      ...current,
      quietHours: { ...(current.quietHours ?? defaultQuietHours()), ...patch },
    };
    return nextPrefs;
  });
  if (nextPrefs) persistAccountNotificationPrefs(nextPrefs);
}

export function setGlobalNoticePrefs(patch: Partial<MessageNoticePrefs>): void {
  let nextPrefs: MessageNoticePrefs | undefined;
  useMessageNotices.getState().set((current) => {
    nextPrefs = { ...current, ...patch };
    return nextPrefs;
  });
  if (nextPrefs) persistAccountNotificationPrefs(nextPrefs);
}

export function useMuted(spaceId: string, muteId: string, what: string) {
  const space = useMessageNotices(
    (state) =>
      state.value.muted.includes(spaceId) ||
      isOverrideMuted(state.value.overrides?.[spaceNoticeKey(spaceId)]),
  );
  const targetKey = muteId.includes("/") ? `channel:${muteId}` : `space:${muteId}`;
  const own = useMessageNotices(
    (state) =>
      state.value.muted.includes(muteId) || isOverrideMuted(state.value.overrides?.[targetKey]),
  );
  const bySpace = space && muteId !== spaceId;
  return {
    muted: space || own,
    bySpace,
    toggle: () => setMutedWithNotice(muteId, !own, what),
    muteFor: (durationMs?: number, label?: string) =>
      setMutedWithNotice(muteId, true, what, durationMs, label),
    unmute: () => setMutedWithNotice(muteId, false, what),
  };
}
