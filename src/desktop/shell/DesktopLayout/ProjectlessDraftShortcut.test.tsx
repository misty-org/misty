import { afterEach, beforeEach, it, vi, expect } from "vitest";
import { cleanup, render, screen, fireEvent } from "@testing-library/react";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { useProjectlessDraftShortcut } from "./use_projectless_draft_shortcut";

const env = vi.hoisted(() => ({
  account: "me",
  space: "space",
  signedOut: false,
  generation: 1,
  profile: "profile",
  window: "window",
  tauri: true,
  open: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
  isAPISignedOut: () => env.signedOut,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.window,
  spaceWindow: () => ({ spaceId: env.space }),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: env.open }));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => env.tauri,
}));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));

function Workspace({ region = "" }: { region?: string }) {
  useProjectlessDraftShortcut("me", "space");
  return (
    <div
      className={region === "terminal" ? "xterm" : ""}
      hidden={region === "hidden"}
      data-herdr-stage={region === "herdr" ? "" : undefined}
    >
      <textarea aria-label="Draft" defaultValue="Keep me" />
      {region === "dialog" && <div role="dialog" />}
    </div>
  );
}
const send = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const key = (init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement!, {
    key: "n",
    code: "KeyN",
    metaKey: true,
    altKey: true,
    ...init,
  });
const bind = (overrides: { commandId: string; primary: string | null }[] = []) =>
  useSettingsStore.setState({ shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides }) });
beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(env, {
    account: "me",
    space: "space",
    signedOut: false,
    generation: 1,
    profile: "profile",
    window: "window",
    tauri: true,
  });
  bind();
  window.addEventListener("keydown", send, true);
});
afterEach(() => {
  cleanup();
  useSettingsStore.setState({ shortcuts: null });
  window.removeEventListener("keydown", send, true);
});
function focus(region?: string) {
  render(<Workspace region={region} />);
  const field = screen.getByLabelText("Draft");
  field.focus();
  return field as HTMLTextAreaElement;
}
it("opens a fresh unsent tab with no route content and keeps the old draft", () => {
  const field = focus();
  expect(key({ repeat: true })).toBe(true);
  expect(key({ isComposing: true })).toBe(true);
  expect(key()).toBe(false);
  expect(env.open).toHaveBeenCalledExactlyOnceWith("/draft", true);
  expect(field.value).toBe("Keep me");
});
it("obeys a remapped projectless shortcut", () => {
  bind([{ commandId: "chat.newWithoutProject", primary: "Cmd+Option+U" }]);
  focus();
  expect(key()).toBe(true);
  expect(key({ key: "u", code: "KeyU" })).toBe(false);
  expect(env.open).toHaveBeenCalledExactlyOnceWith("/draft", true);
});
it.each(["terminal", "herdr", "hidden", "dialog"])("leaves %s alone", (region) => {
  focus(region);
  expect(key()).toBe(true);
  expect(env.open).not.toHaveBeenCalled();
});
it.each([
  { account: "other" },
  { space: "another" },
  { generation: 2 },
  { profile: "other" },
  { window: "other" },
  { signedOut: true },
  { tauri: false },
])("checks desktop identity at dispatch (%o)", (update) => {
  focus();
  Object.assign(env, update);
  expect(key()).toBe(true);
  expect(env.open).not.toHaveBeenCalled();
});
