import { DesktopColors } from "@/features/app-windows";
import { useAppThemeStore } from "@/features/settings";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useDevicePreferences, useSettingsStore } from "@/features/settings";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { AppearanceShortcuts } from "./AppearanceShortcuts";

const host = vi.hoisted(() => ({ notice: vi.fn(), edit: vi.fn(), generation: 3 }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: host.notice }));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPISessionGeneration: () => host.generation,
}));
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const key = (letter: string, element: HTMLElement = document.body, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(element, {
    code: "Key" + letter,
    key: letter,
    metaKey: true,
    shiftKey: true,
    altKey: true,
    ...extra,
  });
const saved = useDevicePreferences.getState();
const settings = useSettingsStore.getState();
function theme(mode: string) {
  useSettingsStore.setState({
    settings: { path: "fixture", document: { appearance: { theme_mode: mode } } },
    working: false,
  });
}
beforeEach(() => {
  host.generation = 3;
  vi.resetAllMocks();
  Element.prototype.scrollIntoView = () => {};
  theme("dark");
  host.edit.mockImplementation(async (_id: string, mode: string) => theme(mode));
  useDevicePreferences.setState({ ready: true, dirty: false, edit: host.edit });
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  cleanup();
  useDevicePreferences.setState(saved);
  useSettingsStore.setState(settings);
});
it("cycles System, Light and Dark through the device preference writer and ignores a held key", async () => {
  render(<AppearanceShortcuts />);
  for (const mode of ["system", "light", "dark"]) {
    expect(key("L")).toBe(false);
    key("L", document.body, { repeat: true });
    expect(host.edit).toHaveBeenLastCalledWith("app.appearance.theme", mode);
    await waitFor(() => expect(host.notice).toHaveBeenCalledTimes(host.edit.mock.calls.length));
  }
  expect(host.edit).toHaveBeenCalledTimes(3);
});
it("filters the appearance menu and writes only after an explicit selection", async () => {
  render(<AppearanceShortcuts />);
  key("Y");
  const input = await screen.findByPlaceholderText("Find appearance");
  fireEvent.change(input, { target: { value: "Light" } });
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  expect(host.edit).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("option", { name: "Light" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(host.edit).toHaveBeenCalledExactlyOnceWith("app.appearance.theme", "light");
});
it("keeps staged changes, terminal, dialogs and text fields intact and refuses a changed session", async () => {
  render(
    <>
      <AppearanceShortcuts />
      <textarea aria-label="Draft" />
      <div data-terminal-stage="">
        <button>Terminal</button>
      </div>
    </>,
  );
  for (const control of [screen.getByLabelText("Draft"), screen.getByRole("button")]) {
    control.focus();
    key("L", control);
    control.blur();
  }
  useDevicePreferences.setState({ dirty: true });
  key("L");
  useDevicePreferences.setState({ dirty: false });
  key("Y");
  const light = await screen.findByRole("option", { name: "Light" });
  key("L");
  host.generation++;
  fireEvent.click(light);
  expect(host.edit).not.toHaveBeenCalled();
});
it("reports a failed appearance save without claiming success", async () => {
  host.edit.mockRejectedValueOnce(Error("failure"));
  render(<AppearanceShortcuts />);
  key("L");
  await waitFor(() =>
    expect(host.notice).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ tone: "error" })),
  );
});
const paletteKey = "misty.device:workspace-colors-v1";
const canvas = () => document.documentElement.style.getPropertyValue("--misty-theme-bg");
const workspace = () => (
  <>
    <DesktopColors />
    <AppearanceShortcuts />
  </>
);
const control = (name: string) => screen.getByRole("button", { name });
const changeColor = (name: string, value: string) =>
  fireEvent.change(screen.getByLabelText(name + " hex color"), { target: { value } });
afterEach(() => {
  localStorage.removeItem(paletteKey);
  useAppThemeStore.getState().setResolvedTheme("dark");
  vi.restoreAllMocks();
});
it("uses a preview until applied and restores the active mode when remounted", async () => {
  const view = render(workspace());
  const original = canvas();
  expect(key("U")).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Canvas #161f24" }));
  expect(canvas()).toBe(original);
  expect(localStorage.getItem(paletteKey)).toBeNull();
  fireEvent.click(control("Apply colors"));
  expect(canvas()).toBe("#161f24");
  expect(host.edit).not.toHaveBeenCalled();
  view.unmount();
  expect(canvas()).toBe(original);
  render(workspace());
  expect(canvas()).toBe("#161f24");
  act(() => useAppThemeStore.getState().setResolvedTheme("light"));
  expect(canvas()).toBe(original);
  act(() => useAppThemeStore.getState().setResolvedTheme("dark"));
  expect(canvas()).toBe("#161f24");
  key("U");
  fireEvent.click(control("Reset dark"));
  fireEvent.click(control("Apply colors"));
  expect(canvas()).toBe(original);
  expect(localStorage.getItem(paletteKey)).toBeNull();
});
it("reserves text entry, then toggles closed without applying edits", () => {
  render(workspace());
  key("U");
  changeColor("Canvas", "#161f24");
  const field = screen.getByLabelText("Canvas hex color");
  field.focus();
  key("U", field);
  expect(screen.queryByRole("dialog")).toBeTruthy();
  const button = control("Cancel");
  button.focus();
  key("U", button);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(localStorage.getItem(paletteKey)).toBeNull();
});
it.each(["session", "another window", "storage"])(
  "rejects a failed or stale device edit (%s)",
  (reason) => {
    render(workspace());
    key("U");
    changeColor("Canvas", "#161f24");
    if (reason === "session") host.generation++;
    if (reason === "another window") localStorage.setItem(paletteKey, "{}");
    if (reason === "storage")
      vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
        throw Error("unavailable");
      });
    fireEvent.click(control("Apply colors"));
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(canvas()).not.toBe("#161f24");
  },
);
it("accepts only known tokens from other windows and ignores malformed colors", () => {
  render(workspace());
  const original = canvas();
  function changed(value: unknown) {
    localStorage.setItem(paletteKey, JSON.stringify(value));
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: paletteKey }));
    });
  }
  changed({ dark: { canvas: "#161f24", accent: "#112233", other: "url(foo)" } });
  expect(canvas()).toBe("#161f24");
  changed({ dark: { canvas: "#161f24", accent: "url(foo)" } });
  expect(canvas()).toBe(original);
});
