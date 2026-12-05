import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Handler = (event: { payload: unknown }) => void;
const listeners = vi.hoisted(() => new Map<string, Handler>());
const shortcut = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    return () => undefined;
  }),
}));
vi.mock("@/shared/hooks/use_app_zoom", () => ({ getAppliedAppRenderScale: () => 2 }));
vi.mock("@/features/shortcuts", () => ({ invokeShortcutCommand: shortcut }));

import { listenBrowserInteractionEvents } from "./browser_interaction_listeners";

let disposed = false;
const fire = (name: string, payload: unknown) => listeners.get(`misty://${name}`)!({ payload });

beforeEach(async () => {
  document.elementFromPoint = () => null;
  disposed = false;
  shortcut.mockReset();
  await Promise.all(listenBrowserInteractionEvents({ isDisposed: () => disposed }));
});

afterEach(() => {
  document.body.innerHTML = "";
});

it("passes the page's pointer on in the window's points", () => {
  const seen = vi.fn();
  window.addEventListener("misty:browser-pointer", seen);
  fire("browser-pointer", { x: 100, y: 50, inside: true });
  fire("browser-pointer", { x: 1, y: 1, inside: false });
  disposed = true;
  fire("browser-pointer", { x: 4, y: 4, inside: true });
  window.removeEventListener("misty:browser-pointer", seen);
  expect(seen).toHaveBeenCalledTimes(1);
  expect((seen.mock.calls[0]![0] as CustomEvent).detail).toEqual({ x: 50, y: 25 });
});

it("lets go of the window's focus when the page takes it", () => {
  const field = document.createElement("input");
  document.body.append(field);
  field.focus();
  fire("browser-focus", { id: "page-1" });
  expect(document.activeElement).toBe(document.body);
  field.focus();
  fire("browser-page-pointer-down", { x: 0, y: 0 });
  expect(document.activeElement).toBe(document.body);
});

it("goes back and forward with the mouse's side buttons", async () => {
  fire("browser-page-pointer-down", { x: 0, y: 0, navigate: "back" });
  await vi.waitFor(() => expect(shortcut).toHaveBeenLastCalledWith("navigation.back"));
  fire("browser-page-pointer-down", { x: 0, y: 0, navigate: "forward" });
  await vi.waitFor(() => expect(shortcut).toHaveBeenLastCalledWith("navigation.forward"));
  disposed = true;
  fire("browser-page-pointer-down", { x: 0, y: 0, navigate: "back" });
  fire("browser-focus", { id: "page-1" });
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(shortcut).toHaveBeenCalledTimes(2);
});
