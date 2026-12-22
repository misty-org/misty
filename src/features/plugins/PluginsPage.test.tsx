import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { pluginScope } from "./index";
import { change, restore } from "./library";
import { bundled, inspect, maxManifestBytes } from "./manifest";
import {
  desktopPageFromRoute,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows/tabs/route_surface";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  shortcut: vi.fn(() => true),
  fallback: undefined as undefined | ((e: KeyboardEvent) => boolean),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/shortcuts", () => ({
  invokeShortcutCommand: env.shortcut,
  detectShortcutPlatform: () => "macos",
  registerShortcutFallback: (fn: (e: KeyboardEvent) => boolean) => {
    env.fallback = fn;
    return () => {
      env.fallback = undefined;
    };
  },
}));
const scope = pluginScope("user", "default", "alpha");
const store = new Map<string, { revision: number; state: unknown }>();
beforeEach(() => {
  store.clear();
  vi.clearAllMocks();
  env.invoke.mockImplementation(async (command: string, args) => {
    const current = store.get(args.scope) ?? { revision: 0, state: null };
    if (command === "settings_session_state") return current;
    if (command !== "settings_session_commit") throw Error("Unexpected native action");
    if (current.revision !== args.revision) throw Error("SETTINGS_REVISION_CONFLICT");
    const result = { revision: current.revision + 1, state: args.document };
    store.set(args.scope, result);
    return result;
  });
});
afterEach(cleanup);
const file = (version = "1.0.0") => ({
  manifestVersion: 2,
  execution: "declarative",
  id: "demo",
  name: "Team helper",
  version,
  engines: { orca: ">=1.4.300" },
  capabilities: [],
  contributes: {
    commands: [{ id: "tasks", title: "Show my projects", action: "view.tasks" }],
    keybindings: [{ key: "Mod+Shift+K", command: "tasks" }],
    statusBarItems: [{ id: "item", text: "View project", command: "tasks" }],
  },
});

it("gives Personal and each Space distinct routable plugin tabs", () => {
  for (const root of ["", "/spaces/a", "/spaces/b"]) {
    expect(desktopPageFromRoute(root + "/plugins?preview")).toBe("plugins");
    expect(workspaceSurfaceFromRoute(root + "/plugins")).toMatchObject({
      title: "Plugins",
      route: root + "/plugins",
    });
  }
  expect(desktopPageFromRoute("/spaces/other/plugins/wrong")).toBeNull();
  expect(pluginScope("user", "default", null)).not.toBe(scope);
  expect(pluginScope("user", "work", "alpha")).not.toBe(scope);
});
it("refuses oversized, forged, malformed and unimplemented declarations even during restore", () => {
  expect(() => inspect(" ".repeat(maxManifestBytes + 1))).toThrow(/128 KB/);
  const item = file();
  item.contributes.commands[0].action = "misty.settings";
  expect(() => inspect(JSON.stringify(item))).toThrow();
  const unsupported = inspect(JSON.stringify({ ...file(), engines: { orca: ">=99.0.0" } }));
  expect(() => change([], { install: unsupported })).toThrow();
  const state = { plugins: [{ text: unsupported.text, source: "file", enabled: true }] };
  expect(restore({ revision: 1, state }).installed[0]?.enabled).toBe(false);
  expect(inspect(bundled[0].text).key).not.toBe(bundled[0].key);
});

const cli = vi.hoisted(() => ({ inventory: vi.fn(), add: vi.fn() }));
vi.mock("@/features/engine-config/mcp", () => ({ mcpAPI: cli }));
vi.mock("@/features/agents", () => ({ computerKit: vi.fn() }));
vi.mock("@/api/cache/cached_resource", () => ({ refreshWatchedCachedResources: vi.fn() }));
const personal = pluginScope("user", "default", null);
const server = {
  name: "files",
  command: "runner",
  args: ["--path", "my files"],
  env: { COLOR: "blue" },
};
function inventory(entries: unknown[] = []) {
  return {
    engines: [{ id: "codex", available: true, support: "native", config: { entries, errors: [] } }],
  };
}
function serverRelease(mcpServers: unknown[] = [server]) {
  return inspect(JSON.stringify({ ...file(), contributes: { mcpServers } }));
}
it("rejects misleading, reserved and credential-bearing MCP definitions before saving", () => {
  for (const bad of [
    { ...server, name: "MistY" },
    { ...server, command: "--target" },
    { ...server, args: ["abc\u202exyz"] },
    { ...server, env: { API_TOKEN: "private" } },
    { name: "tools", url: "https://example.test/tools?token=secret" },
    { name: "tools", url: "http://example.test/tools" },
  ])
    expect(() => serverRelease([bad])).toThrow();
  expect(serverRelease([{ name: "tools", url: "https://example.test/tools" }]).unsupported).toEqual(
    [],
  );
});
