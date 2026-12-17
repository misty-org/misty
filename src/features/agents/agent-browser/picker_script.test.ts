// Run the exact isolated-world source against a synthetic document and clock.
// There is no WebKit, vendor session or live page in this fixture.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const source = readFileSync("src-tauri/src/browser/pages/view_ops/pick_element.js", "utf8");
type EventFields = {
  target: Element;
  isTrusted: boolean;
  button: number;
  detail: number;
  type: string;
  key?: string;
};

function world() {
  const handlers = new Map<string, (event: EventFields) => void>();
  const target = document.createElement("button");
  target.textContent = "Private text";
  target.id = "private";
  target.className = "private";
  document.body.append(document.createElement("div"), target);
  const receiver = {
    addEventListener: (name: string, handler: (event: EventFields) => void) =>
      handlers.set(name, handler),
    removeEventListener: (name: string) => handlers.delete(name),
  };
  Object.assign(receiver, { top: receiver });
  const location = { href: "https://example.invalid/document" };
  const pick = runInNewContext("(" + source + ")", {
    setTimeout,
    clearTimeout,
    window: receiver,
    location,
    document,
  }) as (action: "start" | "cancel" | "verify", token: string) => Promise<string | null>;
  const send = (type: string, trusted = true, detail = 1) => {
    const overlay = document.querySelector("[popover]")!;
    handlers.get(type)?.({
      target: overlay,
      isTrusted: trusted,
      type,
      detail,
      key: "Escape",
      button: 0,
      ...{ preventDefault: vi.fn(), stopImmediatePropagation: vi.fn() },
    });
  };
  Object.defineProperty(document, "elementsFromPoint", {
    configurable: true,
    value: () => [document.querySelector("[popover]"), target],
  });
  return { pick, send, target, location, handlers };
}

beforeEach(() => {
  vi.useFakeTimers();
  Object.defineProperty(HTMLElement.prototype, "showPopover", {
    configurable: true,
    value: () => {},
  });
});
afterEach(() => {
  vi.useRealTimers();
  Reflect.deleteProperty(document, "elementsFromPoint");
  Reflect.deleteProperty(HTMLElement.prototype, "showPopover");
  document.body.replaceChildren();
  document.querySelector("[popover]")?.remove();
});

it("ignores synthetic and keyboard clicks, reveals only structure, and detects a detached or replaced target", async () => {
  const { pick, send, target, handlers } = world();
  const result = pick("start", "fresh");
  send("click", false);
  send("click", true, 0);
  expect(handlers.has("click")).toBe(true);
  send("click");
  expect(await result).toBe("[2]");
  expect(handlers.has("click")).toBe(false);
  expect(await pick("verify", "wrong")).toBeNull();
  expect(await pick("verify", "fresh")).toBe("[2]");
  target.replaceWith(target.cloneNode(true));
  expect(await pick("verify", "fresh")).toBeNull();
});

it("rejects navigation, form descendants, Escape, and stale session cancellation", async () => {
  const { pick, send, target, location } = world();
  const result = pick("start", "fresh");
  await pick("cancel", "other");
  send("click");
  expect(await result).toBe("[2]");
  location.href = "https://example.invalid/different";
  expect(await pick("verify", "fresh")).toBeNull();
  const second = pick("start", "new");
  target.setAttribute("contenteditable", "true");
  send("click");
  expect(await second).toBeNull();
  const third = pick("start", "last");
  send("keydown");
  expect(await third).toBeNull();
});

it("tears down the picker on cancellation and expiry without keeping page listeners", async () => {
  const { pick, send, handlers } = world();
  const result = pick("start", "a");
  await pick("cancel", "a");
  expect(await result).toBeNull();
  const timed = pick("start", "b");
  await vi.advanceTimersByTimeAsync(8500);
  expect(await timed).toBeNull();
  expect(handlers.size).toBe(0);
  expect(document.querySelector("[popover]")).toBeNull();
  const success = pick("start", "c");
  send("click");
  expect(await success).toBe("[2]");
  await vi.advanceTimersByTimeAsync(120000);
  expect(await pick("verify", "c")).toBeNull();
  expect(handlers.size).toBe(0);
});
