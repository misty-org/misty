import {
  noticeKinds,
  notificationSeverities,
  type NoticeKind,
  type NotificationSeverity,
} from "@misty/work/notices/phone_notices";
import {
  DEFAULT_SEVERITY_SOUNDS,
  isSoundChoice,
  playChime,
  type SoundChoice,
} from "@/shared/lib/chimes";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { shouldAlertDesktop } from "@/shared/lib/notification_preferences";

export type SeveritySoundMap = Record<NotificationSeverity, SoundChoice>;

export interface SoundPreferences {
  agentFinished: boolean;
  agentNeedsInput: boolean;
  join: boolean;
  leave: boolean;
  personJoined: boolean;
  personLeft: boolean;
  mute: boolean;
  unmute: boolean;
  severitySounds: SeveritySoundMap;
}

const booleanDefaults = {
  agentFinished: true,
  agentNeedsInput: true,
  join: true,
  leave: true,
  personJoined: true,
  personLeft: true,
  mute: true,
  unmute: true,
};

const defaults: SoundPreferences = {
  ...booleanDefaults,
  severitySounds: { ...DEFAULT_SEVERITY_SOUNDS },
};

let masterAgentSoundsEnabled = true;

/** Synced by HostAlerts so shared modules can respect `agents.run_sounds` without importing features. */
export function setMasterAgentSoundsEnabled(enabled: boolean): void {
  masterAgentSoundsEnabled = enabled;
}

export const useSoundPreferences = createDeviceSetting<SoundPreferences>({
  scope: "sound-preferences",
  defaults,
  normalize(stored) {
    const value: SoundPreferences = {
      ...booleanDefaults,
      severitySounds: { ...DEFAULT_SEVERITY_SOUNDS },
    };
    if (stored && typeof stored === "object") {
      const record = stored as Partial<SoundPreferences>;
      for (const id of Object.keys(booleanDefaults) as (keyof typeof booleanDefaults)[]) {
        value[id] = record[id] !== false;
      }
      if (record.severitySounds && typeof record.severitySounds === "object") {
        const storedMap = record.severitySounds as Partial<Record<NotificationSeverity, unknown>>;
        for (const sev of notificationSeverities) {
          if (isSoundChoice(storedMap[sev])) {
            value.severitySounds[sev] = storedMap[sev];
          }
        }
      } else {
        // Seamless migration from legacy boolean agentFinished / agentNeedsInput switches.
        if (record.agentFinished === false) value.severitySounds.done = "none";
        if (record.agentNeedsInput === false) value.severitySounds.needs_action = "none";
      }
    }
    return value;
  },
});

/** Updates the chime of one kind of notification and keeps legacy host boolean mirrors in sync. */
export function setKindSound(kind: NoticeKind, sound: SoundChoice): void {
  useSoundPreferences.getState().set((current) => {
    const severitySounds: SeveritySoundMap = { ...current.severitySounds };
    for (const { id, severities } of noticeKinds)
      if (id === kind) for (const severity of severities) severitySounds[severity] = sound;
    const next: SoundPreferences = { ...current, severitySounds };
    if (kind === "update") next.agentFinished = sound !== "none";
    if (kind === "needs_you") next.agentNeedsInput = sound !== "none";
    return next;
  });
}

/**
 * Plays the configured Web Audio chime for a notification severity when alerts & sounds are active.
 * Pass `force: true` for explicit Settings previews.
 */
export function playSeverityChime(
  severity: NotificationSeverity,
  options: { hostDeviceId?: string; force?: boolean; signal?: AbortSignal } = {},
): Promise<void> {
  const choice = useSoundPreferences.getState().value.severitySounds[severity];
  if (choice === "none") return Promise.resolve();
  if (!options.force) {
    if (!masterAgentSoundsEnabled) return Promise.resolve();
    if (!shouldAlertDesktop(severity, options.hostDeviceId)) return Promise.resolve();
  }
  return playChime(choice, { signal: options.signal });
}
