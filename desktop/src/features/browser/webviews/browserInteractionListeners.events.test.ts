import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Handler = (event: { payload: unknown }) => void;
const listeners = vi.hoisted(() => new Map<string, Handler>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    return () => undefined;
  }),
}));

import { watchBrowserKeyboard } from "@app/windows";
import { listenBrowserInteractionEvents } from "./browserInteractionListeners";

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

it("carries on in the field the page interrupted once the cursor is back", () => {
  const stop = watchBrowserKeyboard();
  const field = document.createElement("textarea");
  field.value = "half a thought";
  const page = document.createElement("div");
  page.setAttribute("data-browser-page-host", "");
  document.body.append(field, page);
  field.focus();
  field.setSelectionRange(4, 4);
  fire("browser-focus", { id: "page-1" });
  window.dispatchEvent(new Event("focus"));
  page.dispatchEvent(new MouseEvent("pointermove", { bubbles: true }));
  expect(document.activeElement).toBe(document.body);
  field.dispatchEvent(new MouseEvent("pointermove", { bubbles: true }));
  expect(document.activeElement).toBe(field);
  expect(field.selectionStart).toBe(4);
  stop();
});
