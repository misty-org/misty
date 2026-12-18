import { useRef } from "react";
import { cleanup, render, screen, fireEvent } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { useBrowserCommands } from "./use_browser_commands";
const host = vi.hoisted(() => ({ pick: vi.fn(), navigate: vi.fn(), hardReload: vi.fn() }));
vi.mock("@/features/settings", () => ({
  useSettingsStore: {
    getState: () => ({
      shortcuts: { effectiveBindings: [], overrides: [], detectedPlatform: "macos" },
    }),
  },
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({ agentTab: vi.fn(), closeAgentTab: vi.fn() }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@/features/shortcuts", async () => import("@/features/shortcuts/Runtime"));

function Frame({ locked = false }: { locked?: boolean }) {
  const section = useRef<HTMLElement>(null);
  const field = useRef(null);
  useBrowserCommands({
    view: {
      id: "v",
      label: "main",
      tabs: ["one"],
      shownScope: "one",
      status: "done",
      lastActed: 0,
      taskId: "",
    },
    page: "agent-a",
    section,
    field,
    locked,
    ...host,
    show: vi.fn(),
    add: vi.fn(),
  });
  return (
    <section ref={section} data-browser-shortcuts="agent-a">
      <button>Toolbar</button>
      <input aria-label="Address" />
    </section>
  );
}

const key = (extra: KeyboardEventInit = {}) => ({
  key: "c",
  code: "KeyC",
  metaKey: true,
  cancelable: true,
  ...extra,
});
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
beforeEach(() => {
  vi.clearAllMocks();
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  window.getSelection()?.removeAllRanges();
  cleanup();
});

it("reserves ordinary copy for a page, existing text selection and the address field", () => {
  render(<Frame />);
  const toolbar = screen.getByRole("button");
  fireEvent.keyDown(screen.getByRole("textbox"), key());
  expect(dispatchShortcutEvent(new KeyboardEvent("keydown", key()), false, "agent-a")).toBe(false);
  const range = document.createRange();
  range.selectNodeContents(toolbar);
  window.getSelection()?.addRange(range);
  fireEvent.keyDown(toolbar, key());
  expect(host.pick).not.toHaveBeenCalled();
  window.getSelection()?.removeAllRanges();
  fireEvent.keyDown(toolbar, key());
  expect(host.pick).toHaveBeenCalledExactlyOnceWith("copy");
});

it("only allows annotation from the visible active tab and never on a locked run", () => {
  const { rerender } = render(<Frame />);
  const event = () => new KeyboardEvent("keydown", key({ shiftKey: true }));
  expect(dispatchShortcutEvent(event(), false, "other")).toBe(false);
  expect(dispatchShortcutEvent(event(), true, "agent-a")).toBe(false);
  expect(dispatchShortcutEvent(event(), false, "agent-a")).toBe(true);
  rerender(<Frame locked />);
  dispatchShortcutEvent(event(), false, "agent-a");
  expect(host.pick).toHaveBeenCalledExactlyOnceWith("annotate");
});
