import {
  chooseVersionsLimit,
  useSavedVersionsChoice,
  versionChoices,
} from "@features/files/settings/versionsLimit";
import { aiSurfaceAPI, setKeepAwakeForAgents } from "@features/agents";
import { dueReminderChoices } from "@misty/live/notices/phoneNotices";
import {
  readDensityPreset,
  writeDensityPreset,
  type DensityPreset,
} from "@app/windows/settings/appearanceExtras";
import {
  readTypographyPrefs,
  writeTypographyPrefs,
  type TerminalCursorStyle,
  type TypographyPreferences,
} from "@app/windows/settings/typographyPrefs";
import type { DeviceSetting } from "@shared/lib/deviceSetting";
import { useDoNotDisturb } from "@shared/lib/doNotDisturb";
import {
  setGlobalNoticePrefs,
  setQuietHours,
  useMessageNotices,
  type SpaceNotices,
} from "@shared/lib/messageNotices";
import { useTaskNotices, type DueReminder } from "@shared/lib/taskNotices";
import { useTrayHidden } from "@shared/lib/trayHidden";

/** A setting that the app keeps outside its own list. */
interface MoreSetting {
  takes: string;
  fits(value: unknown): boolean;
  read(): unknown;
  write(value: unknown): unknown;
}

type Ways = Pick<MoreSetting, "read" | "write">;

const choice = (values: readonly string[], ways: Ways): MoreSetting => ({
  takes: values.map((value) => JSON.stringify(value)).join(", "),
  fits: (value) => typeof value === "string" && values.includes(value),
  ...ways,
});
const onOff = (ways: Ways): MoreSetting => ({
  takes: "true or false",
  fits: (value) => typeof value === "boolean",
  ...ways,
});
const time = (ways: Ways): MoreSetting => ({
  takes: 'a time such as "22:00"',
  fits: (value) => typeof value === "string" && /^([01]\d|2[0-3]):[0-5]\d$/.test(value),
  ...ways,
});
const font = (field: "interfaceFont" | "codeFont" | "terminalFont"): MoreSetting => ({
  takes: 'the name of an installed font, or "system"',
  // The name goes into a style, so it is letters, digits and little else.
  fits: (value) => typeof value === "string" && /^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,79}$/u.test(value),
  ...typography(field),
});

/** What is saved here may not have been read yet, and a change builds on it. */
async function loaded<T>(store: { getState(): DeviceSetting<T> }): Promise<DeviceSetting<T>> {
  if (!store.getState().loaded) await store.getState().load();
  return store.getState();
}

function typography<Field extends keyof TypographyPreferences>(field: Field): Ways {
  return {
    read: () => readTypographyPrefs()[field],
    write: (value) => writeTypographyPrefs({ ...readTypographyPrefs(), [field]: value }),
  };
}

const notices = async () => (await loaded(useMessageNotices)).value;
const tasks = async () => loaded(useTaskNotices);

/** Each goes the way its own row in Settings goes. Agents may change all of them. */
export const moreSettings: Record<string, MoreSetting> = {
  "notices.do_not_disturb": onOff({
    read: async () => (await loaded(useDoNotDisturb)).value,
    write: async (value) => (await loaded(useDoNotDisturb)).set(value === true),
  }),
  "notices.quiet_hours": onOff({
    read: async () => (await notices()).quietHours?.enabled ?? false,
    write: async (value) => {
      await notices();
      setQuietHours({ enabled: value === true });
    },
  }),
  "notices.quiet_start": time({
    read: async () => (await notices()).quietHours?.start ?? null,
    write: async (value) => {
      await notices();
      setQuietHours({ start: String(value) });
    },
  }),
  "notices.quiet_end": time({
    read: async () => (await notices()).quietHours?.end ?? null,
    write: async (value) => {
      await notices();
      setQuietHours({ end: String(value) });
    },
  }),
  "notices.messages": choice(["all", "mentions", "off"], {
    read: async () => (await notices()).spaces,
    write: async (value) => {
      await notices();
      setGlobalNoticePrefs({ spaces: value as SpaceNotices });
    },
  }),
  "notices.badge": onOff({
    read: async () => (await notices()).badge,
    write: async (value) => {
      await notices();
      setGlobalNoticePrefs({ badge: value === true });
    },
  }),
  "notices.sound": onOff({
    read: async () => (await notices()).sound,
    write: async (value) => {
      await notices();
      setGlobalNoticePrefs({ sound: value === true });
    },
  }),
  "notices.tasks_given": onOff({
    read: async () => (await tasks()).value.assigned,
    write: async (value) =>
      (await tasks()).set((current) => ({ ...current, assigned: value === true })),
  }),
  "notices.task_due": choice(
    dueReminderChoices.map(({ value }) => value),
    {
      read: async () => (await tasks()).value.due,
      write: async (value) =>
        (await tasks()).set((current) => ({ ...current, due: value as DueReminder })),
    },
  ),
  "agents.keep_awake": onOff({
    read: async () => (await aiSurfaceAPI.settings()).settings.keep_awake_for_agents ?? true,
    write: async (value) => {
      const { settings } = await aiSurfaceAPI.updateKeepAwake(value === true);
      await setKeepAwakeForAgents(settings.keep_awake_for_agents ?? value === true);
    },
  }),
  "app.density": choice(["compact", "default", "comfortable"], {
    read: readDensityPreset,
    write: (value) => writeDensityPreset(value as DensityPreset),
  }),
  "app.fonts.interface": font("interfaceFont"),
  "app.fonts.code": font("codeFont"),
  "app.fonts.terminal": font("terminalFont"),
  "app.fonts.terminal_size": {
    takes: "a number from 10 to 24",
    fits: (value) => typeof value === "number" && value >= 10 && value <= 24,
    ...typography("terminalFontSize"),
  },
  "app.fonts.ligatures": onOff(typography("ligatures")),
  "app.terminal.cursor": choice(
    ["bar", "block", "underline"] satisfies TerminalCursorStyle[],
    typography("cursorStyle"),
  ),
  "app.terminal.cursor_blink": onOff(typography("cursorBlink")),
  "app.tray_icon": onOff({
    read: async () => !(await loaded(useTrayHidden)).value,
    write: async (value) => (await loaded(useTrayHidden)).set(value !== true),
  }),
  "files.versions_limit": {
    ...choice(
      versionChoices.map(({ value }) => value),
      {
        read: async () => (await loaded(useSavedVersionsChoice)).value,
        write: (value) => chooseVersionsLimit(String(value)),
      },
    ),
    takes: `${versionChoices.map(({ value }) => JSON.stringify(value)).join(", ")}, in GB`,
  },
};
