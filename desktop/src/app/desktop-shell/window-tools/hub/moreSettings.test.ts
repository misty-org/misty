import catalog from "@misty/agent-kit/tools/actions_generated.json";
import { expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async (): Promise<unknown> => undefined),
  keepAwake: true,
  limit: vi.fn(async () => undefined),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@features/agents", () => ({
  aiSurfaceAPI: {
    settings: async () => ({ settings: { keep_awake_for_agents: mocks.keepAwake } }),
    updateKeepAwake: async (value: boolean) => {
      mocks.keepAwake = value;
      return { settings: { keep_awake_for_agents: value } };
    },
  },
  setKeepAwakeForAgents: async () => undefined,
}));
vi.mock("@features/files/access", () => ({ disk: { setVersionsLimit: mocks.limit } }));

import { definitionById } from "@features/settings/device-preferences/registry";
import { moreSettings } from "./moreSettings";

it("has each setting an agent may change that isn't in the app's own list", () => {
  const update = catalog.actions.find(
    ({ domain, action }) => domain === "app" && action === "settings_update",
  )!;
  const { key } = update.input_schema.properties as unknown as { key: { enum: string[] } };
  expect(Object.keys(moreSettings).sort()).toEqual(
    key.enum.filter((id) => !definitionById.has(id)).sort(),
  );
});

const changes: Record<string, unknown> = {
  "notices.do_not_disturb": true,
  "notices.quiet_hours": true,
  "notices.quiet_start": "21:30",
  "notices.quiet_end": "07:15",
  "notices.messages": "off",
  "notices.badge": false,
  "notices.sound": false,
  "notices.tasks_given": false,
  "notices.task_due": "off",
  "agents.keep_awake": false,
  "app.density": "compact",
  "app.fonts.interface": "Inter",
  "app.fonts.code": "JetBrains Mono",
  "app.fonts.terminal": "SF Mono",
  "app.fonts.terminal_size": 14,
  "app.fonts.ligatures": false,
  "app.terminal.cursor": "block",
  "app.terminal.cursor_blink": false,
  "app.tray_icon": false,
  "files.versions_limit": "25",
};

it.each(Object.entries(moreSettings))("reads back what was written to %s", async (id, setting) => {
  const value = changes[id];
  expect(setting.fits(value)).toBe(true);
  expect(setting.fits(["no such value"])).toBe(false);
  expect(await setting.read()).not.toEqual(value);
  await setting.write(value);
  expect(await setting.read()).toEqual(value);
});

it("keeps a font's name from being anything but a name", () => {
  for (const name of ['x"; color: red', "", "a\nb", "url(https://example.com)"])
    expect(moreSettings["app.fonts.code"]!.fits(name)).toBe(false);
});
