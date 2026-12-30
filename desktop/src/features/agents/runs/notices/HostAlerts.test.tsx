import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import { useSoundPreferences } from "@/shared/lib/sound_preferences";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async () => ({ revision: 0, state: null })),
}));

const host = vi.hoisted(() => ({
  calls: [] as [string, unknown][],
  dnd: false,
  settings: {} as Record<string, boolean>,
  listeners: [] as (() => void)[],
  connected: [] as (() => void)[],
  opened: undefined as ((event: { payload: { route?: string } }) => void) | undefined,
  navigated: [] as string[],
}));

vi.mock("react-router-dom", () => ({
  useNavigate: () => (route: string) => host.navigated.push(route),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (_event: string, handler: typeof host.opened) => {
      host.opened = handler;
      return () => undefined;
    },
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, handler: () => void) => {
    if (event === "misty://host-connected") host.connected.push(handler);
    return () => undefined;
  }),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: unknown) => {
    host.calls.push([command, args]);
  }),
}));
vi.mock("@/features/settings", () => ({
  useDevicePreferences: {
    getState: () => ({ state: {} }),
    subscribe: (listener: () => void) => {
      host.listeners.push(listener);
      return () => undefined;
    },
  },
  resolveSetting: (_state: unknown, id: string) => ({ value: host.settings[id] ?? true }),
}));
vi.mock("@/shared/lib/do_not_disturb", () => ({
  useDoNotDisturb: {
    getState: () => ({ value: host.dnd }),
    subscribe: (listener: () => void) => {
      host.listeners.push(listener);
      return () => undefined;
    },
  },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "acct" }));

import { HostAlerts } from "./HostAlerts";

const defaults = {
  sounds: true,
  notices: true,
  agentFinished: true,
  agentNeedsInput: true,
  notifyNeedsAction: true,
  notifyFailure: true,
  notifyDone: true,
  notifyInfo: true,
};

afterEach(() => {
  cleanup();
  host.calls.length = 0;
  host.listeners.length = 0;
  host.connected.length = 0;
  host.dnd = false;
  host.settings = {};
  useSoundPreferences.setState(useSoundPreferences.getInitialState());
});

it("tells the agents host whether to sound and show alerts, once per change", () => {
  render(<HostAlerts />);
  expect(host.calls).toEqual([["host_alerts", defaults]]);
  for (const listener of host.listeners) listener();
  expect(host.calls).toHaveLength(1);
  host.dnd = true;
  host.settings["agents.run_sounds"] = false;
  for (const listener of host.listeners) listener();
  expect(host.calls.at(-1)).toEqual([
    "host_alerts",
    { ...defaults, sounds: false, notices: false },
  ]);
  expect(host.calls).toHaveLength(2);
});

it("tells a host that Misty attaches to again what was chosen while Misty was closed", async () => {
  render(<HostAlerts />);
  await Promise.resolve();
  expect(host.calls).toEqual([["host_alerts", defaults]]);
  useSoundPreferences.setState(({ value }) => ({ value: { ...value, agentFinished: false } }));
  expect(host.calls.at(-1)).toEqual(["host_alerts", { ...defaults, agentFinished: false }]);
  useSoundPreferences.setState(({ value }) => ({ value: { ...value, mute: false } }));
  expect(host.calls).toHaveLength(2);
  host.dnd = true;
  for (const connected of host.connected) connected();
  expect(host.calls.at(-1)).toEqual([
    "host_alerts",
    { ...defaults, agentFinished: false, notices: false },
  ]);
  for (const connected of host.connected) connected();
  expect(host.calls).toHaveLength(4);
});

it("opens only Misty's own pages from a notice", () => {
  render(<HostAlerts />);
  host.opened!({ payload: { route: "/spaces/s1/chat" } });
  host.opened!({ payload: { route: "//evil.test" } });
  host.opened!({ payload: { route: "https://evil.test" } });
  host.opened!({ payload: {} });
  expect(host.navigated).toEqual(["/spaces/s1/chat"]);
});
