import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PluginRuntime, InstalledPluginStatus, PluginsPage, pluginScope } from "./index";
import { change, restore } from "./library";
import { bundled, inspect, maxManifestBytes } from "./manifest";
import { commandRegistry } from "@/features/commands";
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
const renderHost = (owner: string) => (
  <>
    <PluginRuntime scope={owner} workspace />
    <InstalledPluginStatus scope={owner} workspace alignment="left" />
    <InstalledPluginStatus scope={owner} workspace alignment="right" />
    <PluginsPage key={owner} scope={owner} />
  </>
);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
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
it("installs only on review, contributes to the status bar and palette, then deactivates on scope change", async () => {
  const { rerender } = render(renderHost(scope));
  await waitFor(() => expect(button("Import manifest").hasAttribute("disabled")).toBe(false));
  fireEvent.click(button("Workspace history, Misty"));
  expect(store.size).toBe(0);
  fireEvent.click(button("Install"));
  const back = await screen.findByRole("button", { name: /Back, Go back/ });
  expect(back.closest('[data-plugin-status-bar-group="left"]')).toBeTruthy();
  expect(commandRegistry.getSnapshot().filter((c) => c.id.startsWith("plugin:"))).toHaveLength(2);
  fireEvent.click(back);
  expect(env.shortcut).toHaveBeenCalledWith("navigation.back");
  rerender(renderHost(pluginScope("other", "default", "alpha")));
  expect(screen.queryByRole("button", { name: /Back, Go back/ })).toBeNull();
  expect(commandRegistry.getSnapshot().filter((c) => c.id.startsWith("plugin:"))).toHaveLength(0);
  rerender(renderHost(scope));
  await screen.findByRole("button", { name: /Back, Go back/ });
  fireEvent.click(button("Workspace history, Misty"));
  fireEvent.click(button("Disable"));
  await waitFor(() => expect(screen.queryByRole("button", { name: /Back, Go back/ })).toBeNull());
  fireEvent.click(button("Workspace history, Misty"));
  fireEvent.click(button("Remove"));
  const confirm = await screen.findByRole("alertdialog");
  fireEvent.click(within(confirm).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(store.get("plugins.v1:" + scope)?.state).toEqual({ plugins: [] }));
});
it("imports declarative v2 from file, binds the command, updates and rolls back", async () => {
  render(renderHost(scope));
  await waitFor(() => expect(button("Import manifest").hasAttribute("disabled")).toBe(false));
  const upload = (version: string) =>
    fireEvent.change(screen.getByLabelText("Plugin manifest"), {
      target: { files: [{ size: 400, text: async () => JSON.stringify(file(version)) }] },
    });
  upload("1.0.0");
  fireEvent.click(await screen.findByRole("button", { name: "Install" }));
  fireEvent.click(await screen.findByRole("button", { name: /View project,/ }));
  expect(env.shortcut).toHaveBeenCalledWith("space.open_tasks");
  expect(
    env.fallback?.(new KeyboardEvent("keydown", { key: "K", metaKey: true, shiftKey: true })),
  ).toBe(true);
  upload("1.1.0");
  fireEvent.click(await screen.findByRole("button", { name: "Update" }));
  fireEvent.click(await screen.findByRole("button", { name: "Team helper, Local file" }));
  fireEvent.click(button("Restore version 1.0.0"));
  await waitFor(() =>
    expect(restore(store.get("plugins.v1:" + scope)!).installed[0]?.release.manifest.version).toBe(
      "1.0.0",
    ),
  );
});
it("fails closed on native revision conflicts", async () => {
  render(renderHost(scope));
  await waitFor(() => expect(button("Import manifest").hasAttribute("disabled")).toBe(false));
  fireEvent.click(button("Workspace history, Misty"));
  store.set("plugins.v1:" + scope, { revision: 1, state: { plugins: [] } });
  fireEvent.click(button("Install"));
  await screen.findByText(/another window/);
  expect(store.get("plugins.v1:" + scope)?.revision).toBe(1);
  expect(commandRegistry.getSnapshot().filter((c) => c.id.startsWith("plugin:"))).toHaveLength(0);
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
async function openServer(owner = personal) {
  const release = serverRelease();
  const key = "plugins.v1:" + owner;
  store.set(key, { revision: 1, state: change([], { install: release }) });
  cli.inventory.mockResolvedValue(inventory());
  const view = render(renderHost(owner));
  fireEvent.click(await screen.findByRole("button", { name: "Team helper, Local file" }));
  await screen.findByRole("region", { name: "MCP servers" });
  return view;
}
async function reviewServer() {
  const view = await openServer();
  expect(cli.inventory).not.toHaveBeenCalled();
  fireEvent.click(button("Check local CLIs"));
  fireEvent.click(await screen.findByRole("button", { name: "Review for Codex" }));
  return view;
}
it("shows exact arguments and needs separate approval before creating a local server", async () => {
  await reviewServer();
  expect(screen.getByText(/"my files"/)).toBeTruthy();
  expect(screen.getByText(/across Spaces/)).toBeTruthy();
  fireEvent.click(button("Cancel"));
  expect(cli.add).not.toHaveBeenCalled();
  fireEvent.click(button("Review for Codex"));
  cli.add.mockImplementation(async () => {
    cli.inventory.mockResolvedValue(
      inventory([{ name: "files", scope: "user", command: "runner", argsCount: 2, enabled: true }]),
    );
  });
  fireEvent.click(button("Add files to Codex"));
  await screen.findByText("files added to Codex.");
  expect(cli.add).toHaveBeenCalledExactlyOnceWith({
    name: "files",
    engine: "codex",
    ifAbsent: true,
    headers: [],
    env: [["COLOR", "blue"]],
    target: { transport: "stdio", command: "runner", args: ["--path", "my files"] },
  });
  expect(button(/Name in use/).hasAttribute("disabled")).toBe(true);
});
it("keeps shared plugins out of computer settings", async () => {
  await openServer(scope);
  expect(screen.getByText(/import the same plugin in Personal/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Check local CLIs" })).toBeNull();
  expect(cli.inventory).not.toHaveBeenCalled();
  expect(cli.add).not.toHaveBeenCalled();
});
it("rechecks the reviewed revision before granting any external CLI configuration change", async () => {
  await reviewServer();
  store.set("plugins.v1:" + personal, { revision: 2, state: { plugins: [] } });
  fireEvent.click(button("Add files to Codex"));
  await screen.findByText(/Close this review and refresh/);
  expect(cli.add).not.toHaveBeenCalled();
});
it("does not replace a disabled server installed during review", async () => {
  await reviewServer();
  cli.inventory.mockResolvedValue(inventory([{ name: "FILES", enabled: false }]));
  fireEvent.click(button("Add files to Codex"));
  await screen.findByText(/server name is unavailable/);
  expect(cli.add).not.toHaveBeenCalled();
});
it("drops an outstanding approval when the active owner changes", async () => {
  const view = await reviewServer();
  let finish!: (v: ReturnType<typeof inventory>) => void;
  cli.inventory.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  fireEvent.click(button("Add files to Codex"));
  view.rerender(renderHost(scope));
  finish(inventory());
  await waitFor(() => expect(button("Import manifest").hasAttribute("disabled")).toBe(false));
  expect(cli.add).not.toHaveBeenCalled();
});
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
