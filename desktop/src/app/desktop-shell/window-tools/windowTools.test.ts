import catalog from "@misty/agent-kit/tools/actions_generated.json";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { openRouteEvent } from "@shared/lib/openRoute";

const mocks = vi.hoisted(() => ({
  layout: {} as Record<string, unknown>,
  selectTab: vi.fn(),
  focusView: vi.fn(),
  openSettings: vi.fn(),
  density: vi.fn(),
  invoke: vi.fn(async (_command: string, _input?: unknown): Promise<unknown> => undefined),
  terminals: vi.fn(async (): Promise<unknown[]> => []),
  listeners: new Map<string, (event: { payload: unknown }) => Promise<void>>(),
  owner: vi.fn(async () => undefined),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (name: string, heard: (event: { payload: unknown }) => Promise<void>) => {
      mocks.listeners.set(name, heard);
      return () => mocks.listeners.delete(name);
    },
  }),
}));
vi.mock("@shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("./windowOwner", () => ({ checkWindowOwner: mocks.owner }));
vi.mock("@features/agents", () => ({
  readResourceSessions: mocks.terminals,
  LocalToolRejected: class extends Error {
    constructor(
      readonly code: string,
      message: string,
    ) {
      super(message);
    }
  },
}));
vi.mock("@features/settings", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  openSettings: mocks.openSettings,
}));
vi.mock("@features/build/buildTools", () => {
  const answer = async () => ({ built: true });
  return {
    buildTools: {
      listFolders: answer,
      addFolder: answer,
      listThreads: answer,
      createThread: answer,
      openThread: answer,
      updateThread: answer,
      updateFolder: answer,
      removeFolder: answer,
    },
  };
});
// The Hub's own tools are tried in hubTools.test.ts, and the settings kept elsewhere in moreSettings.test.ts.
vi.mock("./hubTools", async () => {
  const { WINDOW_ACTIONS } = await import("@misty/agent-kit/tools/windowActionsGenerated");
  const ofHub = /^(extensions|engines|storage|git|devices|server|health|hub)\./;
  return {
    hubTools: Object.fromEntries(
      WINDOW_ACTIONS.filter((name) => ofHub.test(name)).map((name) => [
        name,
        async () => ({ done: true }),
      ]),
    ),
  };
});
// Each part of the window has tests of its own.
const standIn = vi.hoisted(() => async (ofPart: RegExp) => {
  const { WINDOW_ACTIONS } = await import("@misty/agent-kit/tools/windowActionsGenerated");
  const names = WINDOW_ACTIONS.filter((name) => ofPart.test(name));
  return Object.fromEntries(names.map((name) => [name, async () => ({ done: true })]));
});
vi.mock("./tabTools", async () => ({ tabTools: await standIn(/^(app\.where$|tabs\.|panes\.)/) }));
vi.mock("./toolkitTools", async () => ({ toolkitTools: await standIn(/^toolkit\./) }));
vi.mock("./windowsTools", async () => ({ windowsTools: await standIn(/^windows\./) }));
vi.mock("./terminalTools", async () => ({ terminalTools: await standIn(/^terminals\./) }));
vi.mock("./ownTools", async () => ({
  ownTools: await standIn(
    /^(workflows|tables|knowledge|jobs|albums|copies|syncs|goals|turns|background|processes|history|voice|issues|workspaces|usage|worktree)\.|^chats\.(sharing|share|unshare)$|^(build\.fork_thread|app\.switch_space)$/,
  ),
}));
vi.mock("./inboxTools", async () => ({ inboxTools: await standIn(/^(inbox\.|app\.search$)/) }));
vi.mock("./hub/moreSettings", () => ({
  moreSettings: {
    "app.density": {
      takes: '"compact", "default"',
      fits: (value: unknown) => value === "compact" || value === "default",
      read: () => "default",
      write: mocks.density,
    },
    "agents.keep_awake": {
      takes: "true or false",
      fits: () => true,
      read: () => Promise.reject(new Error("The device settings are away.")),
      write: () => undefined,
    },
  },
}));
vi.mock("@app/windows", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  useWorkspaceStore: {
    getState: () => ({
      layout: mocks.layout,
      selectTab: mocks.selectTab,
      focusView: mocks.focusView,
    }),
  },
}));

import { workspaceSurfaceFromRoute } from "@app/windows";
import { LocalToolRejected } from "@features/agents";
import { usePreviewTarget } from "@features/agents/work/previewTarget";
import { registerPreferenceWriter } from "@features/settings/device-preferences/bridge";
import { definitionById, projectPreferences } from "@features/settings/device-preferences/registry";
import {
  editPreference,
  initialPreferencesState,
  resolveSetting,
} from "@features/settings/device-preferences/settingResolution";
import { useDevicePreferences } from "@features/settings/device-preferences/store";
import { serveWindowTools } from "./serveWindowTools";

interface Field {
  type?: string | string[];
  enum?: unknown[];
  description?: string;
}
const actions = catalog.actions.filter(({ execution }) => execution === "window");
const nameOf = ({ domain, action }: { domain: string; action: string }) => `${domain}.${action}`;
const fieldsOf = (name: string) =>
  (actions.find((spec) => nameOf(spec) === name)!.input_schema.properties ?? {}) as Record<
    string,
    Field
  >;

const view = (id: string, route: string) => ({ id, title: route, route });
type View = ReturnType<typeof view>;
const leaf = (id: string, views: View[]) => ({
  type: "leaf",
  id,
  activeViewId: views[0]?.id,
  views,
});
function show(first: View[], second: View[] = []) {
  const root = {
    type: "split",
    id: "split-1",
    direction: "horizontal",
    ratio: 0.5,
    first: leaf("pane-1", first),
    second: leaf("pane-2", second),
  };
  mocks.layout = {
    activeTabId: "tab-1",
    focusedPaneId: "pane-1",
    root,
    tabs: [{ id: "tab-1", title: "Tab", root, focusedPaneId: "pane-1" }],
  };
}
let opened: View[] = [];
const opens = (event: Event) => {
  const { route } = (event as CustomEvent<{ route: string }>).detail;
  opened = [...opened, view(`view-${opened.length}`, route)];
  show(opened);
};

let stop: () => void;
const finished = (id: string) =>
  mocks.invoke.mock.calls
    .filter(([command]) => command === "agent_tool_finish")
    .map(([, sent]) => sent as { id: string; answer: Record<string, unknown> })
    .filter((sent) => sent.id === id)
    .map(({ answer }) => answer);
/** Asks as the native side does, and gives the last answer to it. */
async function ask(
  name: string,
  input: Record<string, unknown> = {},
  id: string = crypto.randomUUID(),
) {
  const [domain, action] = name.split(".");
  await mocks.listeners.get("misty://agent-app-tool-call")!({
    payload: { id, run_id: "r", name: `app.misty.${domain}`, input: { ...input, action } },
  });
  return finished(id).at(-1)!;
}
async function call(name: string, input?: Record<string, unknown>) {
  const answer = await ask(name, input);
  const result = answer.result as { content: [{ text: string }]; isError?: true };
  const { text } = result.content[0];
  return { failed: Boolean(result.isError), text, read: () => JSON.parse(text) };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.invoke.mockImplementation(async (command) =>
    command === "project_terminal_ports"
      ? [
          { terminalId: "mode-terminal-1", origin: "http://localhost:5173" },
          { terminalId: "mode-terminal-1", origin: "https://example.com" },
          { terminalId: "mode-terminal-9", origin: "http://localhost:9000" },
        ]
      : undefined,
  );
  mocks.terminals.mockResolvedValue([
    { id: "mode-terminal-1", folder: "/shop", label: "npm run dev" },
    { id: "mode-terminal-2", folder: "/other", label: "other" },
    { id: "mode-terminal-scratch-3", folder: "/shop", label: "scratch" },
  ]);
  opened = [];
  show([]);
  window.addEventListener(openRouteEvent, opens);
  useDevicePreferences.setState({ state: initialPreferencesState({}) });
  registerPreferenceWriter(async (id, value) => {
    const { state } = useDevicePreferences.getState();
    useDevicePreferences.setState({ state: editPreference(state!, id, value) });
  });
  stop = serveWindowTools(() => ({ spaceId: "sp-1", buildScope: "s" }));
});
afterEach(() => {
  stop();
  window.removeEventListener(openRouteEvent, opens);
  registerPreferenceWriter(null);
  usePreviewTarget.setState({ target: undefined });
});

const openProject = () => {
  const open = vi.fn();
  usePreviewTarget.setState({
    target: { scope: "s", workspace: "w", view: "v", root: "/shop", open },
  });
  return open;
};

it("offers every action the catalog leaves to a window", () => {
  const [, offer] = mocks.invoke.mock.calls.find(([name]) => name === "space_tools_offer")!;
  const { tools } = offer as {
    tools: { name: string; inputSchema: { properties: { action: { enum: string[] } } } }[];
  };
  const offered = tools.flatMap(({ name, inputSchema }) =>
    inputSchema.properties.action.enum.map((action) => `${name}.${action}`),
  );
  expect(offered.sort()).toEqual(actions.map(nameOf).sort());
});

const samples: Record<string, unknown> = { url: "http://localhost:5173/shop", key: "app.zoom" };
const valuesOf = (name: string, field: Field): unknown[] =>
  field.enum ?? (field.type === "boolean" ? [true, false] : [samples[name] ?? "Words"]);

it.each(actions.map((spec) => [nameOf(spec), spec] as const))(
  "%s carries out whatever its schema allows",
  async (name, spec) => {
    openProject();
    const fields = Object.entries(fieldsOf(name)).map(
      ([field, schema]) => [field, valuesOf(field, schema)] as const,
    );
    const full = Object.fromEntries(fields.map(([field, all]) => [field, all[0]]));
    const needed = Object.entries(full).filter(([field]) =>
      (spec.required_fields as string[]).includes(field),
    );
    const inputs =
      name === "app.settings_update"
        ? [{ key: "app.zoom", value: 1.25 }]
        : [
            Object.fromEntries(needed),
            full,
            ...fields.flatMap(([field, all]) => all.map((value) => ({ ...full, [field]: value }))),
          ];
    for (const input of inputs) {
      const result = await call(name, input);
      expect(result.failed, `${JSON.stringify(input)}: ${result.text}`).toBe(false);
    }
  },
);

it("opens another page for each page an agent can name", async () => {
  const pages = fieldsOf("app.navigate").page!.enum as string[];
  for (const page of pages) await call("app.navigate", { page });
  expect(mocks.openSettings).toHaveBeenCalled();
  const shown = opened.map(({ route }) => workspaceSurfaceFromRoute(route)?.instanceKey);
  expect(shown).not.toContain(undefined);
  expect(new Set(shown).size).toBe(pages.length - 1);
});

it("goes to a page that is open already, and lists the panes", async () => {
  show([view("view-cal", "/calendar")], [view("view-files", "/files")]);
  const { paneIds, splitIds, paneTrees } = (await call("app.ui_state")).read();
  expect(paneIds).toEqual(["pane-1", "pane-2"]);
  expect(splitIds).toEqual(["split-1"]);
  expect(paneTrees).toHaveLength(1);

  const result = (await call("app.navigate", { page: "calendar" })).read();
  expect(result).toMatchObject({ opened: "/calendar", focused: true, viewId: "view-cal" });
  expect(mocks.selectTab).toHaveBeenCalledWith("tab-1");
  expect(mocks.focusView).toHaveBeenCalledWith("view-cal");
});

it("changes a real setting for each one an agent may change, with every value it is told", async () => {
  const { key: keys, value: told } = fieldsOf("app.settings_update");
  for (const key of keys!.enum as string[]) {
    const setting = definitionById.get(key);
    if (!setting) continue;
    expect(told!.type).toContain(setting.type);
    const free = setting.type === "string" && !setting.enum;
    const all: unknown[] =
      setting.enum ??
      (setting.type === "boolean" ? [true, false] : free ? ["codex"] : [setting.min, setting.max]);
    const words = (await call("app.settings_get", { key })).read().takes as string;
    for (const value of all) {
      if (!free)
        expect(words, key).toContain(typeof value === "string" ? `"${value}"` : String(value));
      expect((await call("app.settings_update", { key, value })).failed, key).toBe(false);
      const state = useDevicePreferences.getState().state!;
      expect(resolveSetting(state, key).value).toBe(value);
      const saved = projectPreferences({}, state.values) as Record<string, Record<string, unknown>>;
      expect(saved[setting.section]![setting.key]).toBe(value);
    }
    expect(all.some((value) => value !== setting.default)).toBe(true);
    const wrong = await call("app.settings_update", {
      key,
      value: free ? "x".repeat(setting.maxLength! + 1) : "no such value",
    });
    expect(wrong.failed, key).toBe(true);
  }
  expect((await call("app.settings_update", { key: "app.zoom", value: "big" })).text).toBe(
    '"big" is not a value of app.zoom. It takes a number from 0.5 to 3.3.',
  );
});

it("reads every setting, also one nobody changed", async () => {
  const read = async (input: Record<string, unknown>) =>
    (await call("app.settings_get", input)).read().values;
  expect(await read({ key: "app.zoom" })).toEqual({ "app.zoom": 1 });
  expect(Object.keys(await read({})).sort()).toEqual(
    [...definitionById.keys(), "app.density", "agents.keep_awake"].sort(),
  );
});

it("changes a setting that the app keeps elsewhere, and says what it takes", async () => {
  expect((await call("app.settings_get", { key: "app.density" })).read()).toMatchObject({
    values: { "app.density": "default" },
    takes: '"compact", "default"',
  });
  expect((await call("app.settings_get", { key: "agents.keep_awake" })).read().values).toEqual({
    "agents.keep_awake": null,
  });
  await call("app.settings_update", { key: "app.density", value: "compact" });
  expect(mocks.density).toHaveBeenCalledWith("compact");
  const wrong = await call("app.settings_update", { key: "app.density", value: "tiny" });
  expect(wrong.text).toBe('"tiny" is not a value of app.density. It takes "compact", "default".');
});

it("lists the dev servers that run in the open project's terminals", async () => {
  expect((await call("preview.list")).read().previews).toEqual([]);
  openProject();
  expect((await call("preview.list")).read()).toEqual({
    workspace: "w",
    root: "/shop",
    previews: [{ url: "http://localhost:5173", terminal: "npm run dev" }],
  });
  expect(mocks.invoke).toHaveBeenCalledWith("project_terminal_ports", {
    modeScope: "s",
    device: false,
    terminalIds: ["mode-terminal-1"],
  });
  mocks.terminals.mockResolvedValue([]);
  expect((await call("preview.list")).read().note).toMatch(/browser_open/);
});

it("opens a preview only of a server a terminal of the project runs", async () => {
  expect((await call("preview.open", { url: "http://localhost:5173" })).failed).toBe(true);
  const open = openProject();
  expect((await call("preview.open", { url: "https://example.com" })).failed).toBe(true);
  const unknown = await call("preview.open", { url: "http://localhost:3000" });
  expect(unknown.failed).toBe(true);
  expect(unknown.text).toContain("Running now: http://localhost:5173");
  expect(open).not.toHaveBeenCalled();

  const result = await call("preview.open", { url: "http://127.0.0.1:5173/dashboard" });
  expect(result.read().opened).toBe("http://localhost:5173");
  expect(open).toHaveBeenCalledWith("mode-terminal-1", "http://localhost:5173");
});

it("does nothing for a run of another window, a tool it lacks or a call nobody waits for", async () => {
  mocks.owner.mockRejectedValueOnce(new LocalToolRejected("app_unavailable", "Not this window."));
  expect(await ask("app.navigate", { page: "files" })).toMatchObject({
    state: "failed",
    code: "app_unavailable",
  });
  expect(await ask("app.erase")).toMatchObject({ state: "failed", code: "tool_unavailable" });
  mocks.invoke.mockRejectedValueOnce(new Error("That tool call is no longer waiting."));
  await ask("app.navigate", { page: "files" }, "late");
  expect(finished("late")).toEqual([{ state: "received" }]);
  expect(opened).toEqual([]);
});
