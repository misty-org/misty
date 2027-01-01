import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tauri: false,
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  unlisten: vi.fn(),
  load: vi.fn(async () => undefined),
  dispatch: vi.fn((..._args: unknown[]) => false),
  invoke: vi.fn((_id: string) => true),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, handler);
    return host.unlisten;
  },
}));
vi.mock("@shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@features/settings", () => ({
  useSettingsStore: { getState: () => ({ load: host.load }) },
}));
vi.mock("@features/settings/shortcuts", () => ({
  dispatchShortcutEvent: host.dispatch,
  invokeShortcutCommand: host.invoke,
}));

const { ShortcutRuntime } = await import("./ShortcutRuntime");

beforeEach(() => {
  host.tauri = false;
  host.listeners.clear();
  for (const fn of [host.unlisten, host.load, host.dispatch, host.invoke]) fn.mockClear();
});
afterEach(cleanup);

describe("the shortcut runtime", () => {
  it("hands every key press to the shortcuts", () => {
    const { unmount } = render(<ShortcutRuntime />);
    act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true })));
    expect(host.dispatch).toHaveBeenCalledTimes(1);
    unmount();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k" }));
    expect(host.dispatch).toHaveBeenCalledTimes(1);
    expect(host.listeners.size).toBe(0);
  });

  it("runs commands and key presses the native side forwards, and reloads changed shortcuts", async () => {
    host.tauri = true;
    const { unmount } = render(<ShortcutRuntime />);
    await act(async () => undefined);
    host.listeners.get("misty://shortcuts-changed")!({ payload: null });
    expect(host.load).toHaveBeenCalled();
    host.listeners.get("misty://shortcut-command")!({ payload: "app.switch_space" });
    expect(host.invoke).toHaveBeenCalledWith("app.switch_space");
    host.listeners.get("misty://browser-shortcut")!({
      payload: {
        id: "1",
        key: "t",
        code: "KeyT",
        altKey: false,
        ctrlKey: false,
        metaKey: true,
        shiftKey: false,
        repeat: false,
        editable: true,
      },
    });
    const [event, editable, page] = host.dispatch.mock.calls.at(-1)! as [
      KeyboardEvent,
      boolean,
      string,
    ];
    expect(page).toBe("1");
    expect(event.key).toBe("t");
    expect(event.metaKey).toBe(true);
    expect(editable).toBe(true);
    unmount();
    expect(host.unlisten).toHaveBeenCalledTimes(3);
  });

  it("drops listeners that arrive after it is gone", async () => {
    host.tauri = true;
    const { unmount } = render(<ShortcutRuntime />);
    unmount();
    await act(async () => undefined);
    expect(host.unlisten).toHaveBeenCalledTimes(3);
  });
});
