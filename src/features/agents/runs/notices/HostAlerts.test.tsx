import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  calls: [] as [string, unknown][],
  dnd: false,
  settings: {} as Record<string, boolean>,
  listeners: [] as (() => void)[],
  connected: [] as (() => void)[],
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

afterEach(cleanup);

it("tells the agents host whether to sound and show alerts, once per change", () => {
  render(<HostAlerts />);
  expect(host.calls).toEqual([["host_alerts", { sounds: true, notices: true }]]);
  for (const listener of host.listeners) listener();
  expect(host.calls).toHaveLength(1);
  host.dnd = true;
  host.settings["agents.run_sounds"] = false;
  for (const listener of host.listeners) listener();
  expect(host.calls.at(-1)).toEqual(["host_alerts", { sounds: false, notices: false }]);
  expect(host.calls).toHaveLength(2);
});

it("tells a host that Misty attaches to again what was chosen while Misty was closed", async () => {
  host.calls.length = 0;
  host.connected.length = 0;
  host.dnd = false;
  host.settings = {};
  render(<HostAlerts />);
  await Promise.resolve();
  expect(host.calls).toEqual([["host_alerts", { sounds: true, notices: true }]]);
  host.dnd = true;
  for (const connected of host.connected) connected();
  expect(host.calls.at(-1)).toEqual(["host_alerts", { sounds: true, notices: false }]);
  for (const connected of host.connected) connected();
  expect(host.calls).toHaveLength(3);
});
