import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Handler = (event: { payload: unknown }) => void;
const listeners = vi.hoisted(() => new Map<string, Handler>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    return () => undefined;
  }),
}));

import { listenBrowserInteractionEvents } from "./browser_interaction_listeners";

let disposed = false;
const fire = (name: string, payload: unknown) => listeners.get(`misty://${name}`)!({ payload });

beforeEach(async () => {
  disposed = false;
  await Promise.all(listenBrowserInteractionEvents({ isDisposed: () => disposed }));
});

afterEach(() => {
  document.body.innerHTML = "";
});

it("lets go of the window's focus when the page takes it", () => {
  const field = document.createElement("input");
  document.body.append(field);
  field.focus();
  fire("browser-focus", { id: "page-1" });
  expect(document.activeElement).toBe(document.body);
  field.focus();
  disposed = true;
  fire("browser-focus", { id: "page-1" });
  expect(document.activeElement).toBe(field);
});
