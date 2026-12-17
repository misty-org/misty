import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { registerBuiltinCommands } from "@/features/commands/builtins";
import { commandRegistry } from "@/features/commands/command_registry";
import {
  dispatchShortcutEvent,
  registerShortcutHandler,
  claimShortcuts,
  invokeShortcutCommand,
} from "./Runtime";

const native = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("@/native/invoke", () => ({ invoke: native }));
vi.mock("@/shared/shortcuts/bindings", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  detectShortcutPlatform: () => "macos" as const,
}));
const cleanup: Array<() => void> = [];
beforeEach(() => {
  useSettingsStore.setState({ shortcuts: null });
  native.mockClear();
});
afterEach(() => {
  for (const remove of cleanup.splice(0)) remove();
  useSettingsStore.setState({ shortcuts: null });
  vi.unstubAllGlobals();
});
const explorer = (target?: HTMLElement) => {
  const event = new KeyboardEvent("keydown", {
    key: "E",
    code: "KeyE",
    metaKey: true,
    shiftKey: true,
    cancelable: true,
  });
  if (target) Object.defineProperty(event, "target", { value: target });
  return event;
};

it("uses the Orca Explorer binding only on the desktop, preserving guest, input and terminal ownership", () => {
  const handle = vi.fn();
  cleanup.push(registerShortcutHandler("workspace.show_explorer", handle));
  const panel = document.createElement("div");
  panel.className = "xterm";
  expect(dispatchShortcutEvent(explorer(panel))).toBe(false);
  panel.className = "";
  const release = claimShortcuts(panel, () => true);
  expect(dispatchShortcutEvent(explorer(panel))).toBe(false);
  release();
  panel.dataset.browserShortcuts = "web";
  expect(dispatchShortcutEvent(explorer(panel))).toBe(false);
  expect(dispatchShortcutEvent(explorer(document.createElement("textarea")))).toBe(false);
  const event = explorer();
  expect(dispatchShortcutEvent(event)).toBe(true);
  expect(event.defaultPrevented).toBe(true);
  expect(handle).toHaveBeenCalledOnce();
});
it("reserves user assignments before implicit defaults and excludes new desktop chords from browser forwarding", () => {
  const snapshot = hydrateShortcutsSnapshot({
    path: "test",
    overrides: [{ commandId: "workspace.show_changes", primary: "Cmd+Shift+E" }],
  });
  useSettingsStore.setState({ shortcuts: snapshot });
  expect(
    snapshot.effectiveBindings.find((row) => row.commandId === "workspace.show_explorer")?.primary,
  ).toBeNull();
  expect(native).toHaveBeenCalledWith("browser_shortcuts_update", expect.anything());
  const payload = (
    native.mock.calls as unknown as [string, { bindings: { shortcut: string }[] }][]
  ).at(-1)![1];
  expect(payload.bindings.map((row) => row.shortcut)).not.toContain("Shift+Cmd+E");
  const files = vi.fn(),
    changes = vi.fn();
  cleanup.push(
    registerShortcutHandler("workspace.show_explorer", files),
    registerShortcutHandler("workspace.show_changes", changes),
  );
  expect(dispatchShortcutEvent(explorer())).toBe(true);
  expect(files).not.toHaveBeenCalled();
  expect(changes).toHaveBeenCalledOnce();
});
it("finds an active command by its donor ID and effective shortcut then invokes from a palette with text focus", () => {
  const snapshot = hydrateShortcutsSnapshot({
    path: "test",
    overrides: [{ commandId: "workspace.show_changes", primary: "Cmd+Shift+Y" }],
  });
  useSettingsStore.setState({ shortcuts: snapshot });
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => f(0));
  registerBuiltinCommands();
  const run = vi.fn();
  const input = document.createElement("input");
  document.body.append(input);
  input.focus();
  cleanup.push(() => input.remove(), registerShortcutHandler("workspace.show_changes", run));
  const command = commandRegistry.get("shortcut:workspace.show_changes")!;
  expect(command.available?.()).toBe(true);
  expect(command.keywords?.()).toEqual(
    expect.arrayContaining(["sidebar.sourceControl.toggle", "Cmd+Shift+Y", "Cmd Shift Y"]),
  );
  expect(invokeShortcutCommand("workspace.show_changes")).toBe(false);
  command.run();
  expect(run).toHaveBeenCalledOnce();
});
