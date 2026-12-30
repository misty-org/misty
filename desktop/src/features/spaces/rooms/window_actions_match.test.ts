import { ACTION_CATALOG, createMistyToolRouter, WINDOW_ACTIONS } from "@misty/runtime";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { openRouteEvent } from "@/shared/lib/open_route";

const mocks = vi.hoisted(() => ({
  views: [] as Array<{ id: string; title: string; route: string }>,
  openSettings: vi.fn(),
  build: vi.fn(() => ({ content: [{ type: "text" as const, text: "{}" }] })),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string) =>
    command === "project_terminal_ports"
      ? [{ terminalId: "mode-terminal-1", origin: "http://localhost:5173", localPreview: true }]
      : undefined,
  ),
}));
vi.mock("@/features/agents", () => ({
  readResourceSessions: async () => [{ id: "mode-terminal-1", folder: "/shop", label: "dev" }],
}));
vi.mock("@/features/settings", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  openSettings: mocks.openSettings,
}));
vi.mock("@/features/app-windows", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  allLayoutViews: () => mocks.views,
  layoutTabs: () => [],
  useWorkspaceStore: { getState: () => ({ layout: {}, focusView: () => true }) },
}));

import { workspaceSurfaceFromRoute } from "@/features/app-windows";
import { registerPreferenceWriter } from "@/features/settings/device-preferences/bridge";
import {
  definitionById,
  projectPreferences,
} from "@/features/settings/device-preferences/registry";
import {
  editPreference,
  initialPreferencesState,
  resolveSetting,
} from "@/features/settings/device-preferences/setting_resolution";
import { useDevicePreferences } from "@/features/settings/device-preferences/store";
import { usePreviewTarget } from "@/features/work/preview_target";
import { createAppControlHost, createWindowActionHandlers } from "./use_misty_domain_tools";

type Field = { type?: string | string[]; enum?: unknown[]; description?: string };
const actions = ACTION_CATALOG.actions.filter(({ execution }) => execution === "window");
const nameOf = (spec: (typeof actions)[number]) => `${spec.domain}.${spec.action}`;
const fieldsOf = (spec: (typeof actions)[number]) =>
  Object.entries((spec.input_schema.properties ?? {}) as Record<string, Field>);

const samples: Record<string, unknown> = {
  "preview.open.url": "http://localhost:5173/shop",
  "app.settings_get.key": "app.zoom",
};
const values = (action: string, name: string, field: Field): unknown[] => {
  if (field.enum) return field.enum;
  if (field.type === "boolean") return [true, false];
  if (field.type === "string") return [samples[`${action}.${name}`] ?? "Words"];
  throw new Error(`${action}.${name} needs a sample value`);
};
/** Inputs that together use each value a schema lists, with every field and with only the required ones. */
function inputsOf(spec: (typeof actions)[number]): Record<string, unknown>[] {
  const action = nameOf(spec);
  // A setting's value depends on its key, so that action has its own test below.
  if (action === "app.settings_update") return [{ key: "app.zoom", value: 1.25 }];
  const fields = fieldsOf(spec).map(
    ([name, field]) => [name, values(action, name, field)] as const,
  );
  const base = Object.fromEntries(fields.map(([name, all]) => [name, all[0]]));
  const required = Object.fromEntries(
    Object.entries(base).filter(([name]) => spec.required_fields.includes(name)),
  );
  return [
    required,
    base,
    ...fields.flatMap(([name, all]) => all.map((value) => ({ ...base, [name]: value }))),
  ];
}

const handlers = createWindowActionHandlers(createAppControlHost(), () => mocks.build);
const call = (action: string, input: Record<string, unknown>) => {
  const [domain, name] = action.split(".") as [string, string];
  return createMistyToolRouter().call(
    domain,
    { action: name, ...input },
    { spaceId: "sp-1", agent: null, windowHandlers: handlers },
  );
};
const opens = (event: Event) => {
  const { route } = (event as CustomEvent<{ route: string }>).detail;
  mocks.views.push({ id: `view-${mocks.views.length}`, title: route, route });
};

beforeEach(() => {
  mocks.views.length = 0;
  window.addEventListener(openRouteEvent, opens);
  useDevicePreferences.setState({ state: initialPreferencesState({}) });
  registerPreferenceWriter(async (id, value) => {
    const { state } = useDevicePreferences.getState();
    useDevicePreferences.setState({ state: editPreference(state!, id, value) });
  });
  usePreviewTarget.setState({
    target: { scope: "s", workspace: "w", view: "v", root: "/shop", open: vi.fn() },
  });
});
afterEach(() => {
  window.removeEventListener(openRouteEvent, opens);
  registerPreferenceWriter(null);
});

it("knows every action the catalog leaves to a window", () => {
  expect(actions.map(nameOf).sort()).toEqual([...WINDOW_ACTIONS].sort());
  expect(Object.keys(handlers).sort()).toEqual([...WINDOW_ACTIONS].sort());
});

it.each(actions.map((spec) => [nameOf(spec), spec] as const))(
  "%s carries out whatever its schema allows",
  async (action, spec) => {
    for (const input of inputsOf(spec)) {
      const result = await call(action, input);
      expect(result.isError, `${JSON.stringify(input)}: ${JSON.stringify(result)}`).toBeFalsy();
    }
  },
);

it("opens another page for each page an agent can name", async () => {
  const navigate = actions.find((spec) => nameOf(spec) === "app.navigate")!;
  const pages = fieldsOf(navigate).find(([name]) => name === "page")![1].enum as string[];
  for (const page of pages) await call("app.navigate", { page });
  expect(mocks.openSettings).toHaveBeenCalled();
  const shown = mocks.views.map(({ route }) => workspaceSurfaceFromRoute(route)?.instanceKey);
  expect(shown).not.toContain(undefined);
  expect(new Set(shown).size).toBe(pages.length - 1);
});

it("changes a real setting for each one an agent may change, with every value it is told", async () => {
  const update = actions.find((spec) => nameOf(spec) === "app.settings_update")!;
  const fields = Object.fromEntries(fieldsOf(update));
  const keys = fields.key!.enum as string[];
  expect(keys).toEqual([...ACTION_CATALOG.writable_setting_allowlist]);
  for (const key of keys) {
    const setting = definitionById.get(key)!;
    expect(setting, key).toBeDefined();
    expect(fields.value!.type).toContain(setting.type);
    const all: unknown[] =
      setting.enum ?? (setting.type === "boolean" ? [true, false] : [setting.min, setting.max]);
    const told = fields.value!.description!.split(`${key}: `)[1]!.split(/\. (?=app\.)/)[0]!;
    for (const value of all) {
      expect(told, key).toContain(typeof value === "string" ? `"${value}"` : String(value));
      expect((await call("app.settings_update", { key, value })).isError, key).toBeFalsy();
      const state = useDevicePreferences.getState().state!;
      expect(resolveSetting(state, key).value).toBe(value);
      const saved = projectPreferences({}, state.values) as Record<string, Record<string, unknown>>;
      expect(saved[setting.section]![setting.key]).toBe(value);
    }
    expect(all.some((value) => value !== setting.default)).toBe(true);
    const wrong = await call("app.settings_update", { key, value: "no such value" });
    expect(wrong.isError, key).toBe(true);
  }
});

it("reads every setting, also one nobody changed", async () => {
  const read = async (input: Record<string, unknown>) => {
    const result = await call("app.settings_get", input);
    return JSON.parse((result.content[0] as { text: string }).text).values;
  };
  expect(await read({ key: "app.zoom" })).toEqual({ "app.zoom": 1 });
  expect(Object.keys(await read({}))).toEqual([...definitionById.keys()]);
});
