import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The package's Node export skips all client layout effects, including
// divider keyboard input. Keep @misty-ui/desktop on its real browser implementation.
vi.mock("react-resizable-panels", async () => {
  const { createRequire } = await import("node:module");
  const manifest = createRequire(import.meta.url).resolve("react-resizable-panels/package.json");
  return import(
    manifest.replace(/package\.json$/, "dist/react-resizable-panels.browser.development.esm.js")
  );
});

const close = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("./terminalApi", () => ({ terminalAPI: { close, list: async () => [] } }));
vi.mock("./TerminalView", () => ({
  TerminalView: (props: { id: string; cwd: string; focused?: boolean; onCloseTab(): void }) => (
    <div className="terminal-host" data-id={props.id} data-focused={props.focused}>
      Shell in {props.cwd}
      <button type="button" onClick={props.onCloseTab}>
        Exit shell
      </button>
    </div>
  ),
}));

import TerminalPanel from "./TerminalPanel";
import { useTerminalStore } from "./terminalStore";

/** Opens the panel once it knows which of the folder's shells still run. */
const open = (folder: string) =>
  act(async () => void render(<TerminalPanel chat="c1" folder={folder} />));

const tabs = () => useTerminalStore.getState().tabsByChat.c1 ?? [];

beforeEach(() => {
  close.mockClear();
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {} });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("TerminalPanel", () => {
  it("opens a first terminal in the folder", async () => {
    await open("/repo");
    expect(tabs()).toHaveLength(1);
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
  });

  it("shows the terminal picked for the chat", async () => {
    await open("/repo");
    const first = tabs()[0]!.id;
    act(() => void useTerminalStore.getState().newTab("c1", "/other"));
    expect(screen.getByText("Shell in /other")).toBeTruthy();
    act(() => useTerminalStore.getState().selectTab("c1", first));
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
  });

  it("uses a labeled split handle and keeps the remaining shell on close", async () => {
    await open("/repo");
    const original = tabs()[0]!.id;
    fireEvent.click(screen.getByRole("button", { name: "Split horizontally" }));
    const divider = screen.getByLabelText("Resize terminal panes");
    expect(divider.classList.contains("w-px")).toBe(true);
    expect(divider.classList.contains("bg-charcoal-border")).toBe(true);
    expect(document.querySelectorAll("[data-terminal-pane-bar]")).toHaveLength(3);
    expect(document.querySelectorAll('[data-slot="terminal-pane-mark"]')).toHaveLength(3);
    expect(screen.getAllByText("Shell in /repo")).toHaveLength(2);
    fireEvent.click(screen.getAllByRole("button", { name: "Close pane" })[0]!);
    expect(close).toHaveBeenCalledExactlyOnceWith(original);
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
    expect(tabs()[0]!.panes?.[0]!.id).not.toBe(original);
  });

  it("closes a terminal when its shell exits, and opens a fresh one", async () => {
    await open("/repo");
    const first = tabs()[0]!.id;
    fireEvent.click(screen.getByRole("button", { name: "Exit shell" }));
    expect(close).toHaveBeenCalledTimes(1);
    expect(tabs()).toHaveLength(1);
    expect(tabs()[0]!.id).not.toBe(first);
  });
});

it("restores each tab's active split and sizes, and resets a divider on double click", async () => {
  const store = useTerminalStore.getState();
  const first = store.newTab("c1", "/one");
  store.splitTab("c1", first, "horizontal");
  await open("/one");
  const pane = (n: number) => screen.getByRole("button", { name: "Focus Pane " + n });
  expect(pane(2).getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(pane(1));
  expect(pane(1).getAttribute("aria-pressed")).toBe("true");
  fireEvent.keyDown(screen.getByLabelText("Resize terminal panes"), { key: "ArrowRight" });
  const sizes = tabs()[0]!.paneSizes;
  expect(sizes?.[0]).toBeGreaterThan(50);
  act(() => {
    store.newTab("c1", "/two");
  });
  act(() => {
    store.selectTab("c1", first);
  });
  expect(pane(1).getAttribute("aria-pressed")).toBe("true");
  expect(tabs()[0]!.paneSizes).toEqual(sizes);
  fireEvent.doubleClick(screen.getByLabelText("Resize terminal panes"));
  expect(tabs()[0]!.paneSizes).toEqual([50, 50]);
  expect(close).not.toHaveBeenCalled();
});

it("cycles a thread's existing terminals from the keyboard and the menu", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
  await open("/one");
  const host = () => document.querySelector<HTMLElement>('.terminal-host[data-focused="true"]')!;
  const first = host().dataset.id;
  const key = (key: string, shiftKey = false) =>
    fireEvent.keyDown(host(), { key, shiftKey, metaKey: true });
  key("d");
  const split = host().dataset.id;
  expect(split).not.toBe(first);
  key("n");
  const next = host().dataset.id;
  expect(tabs()).toHaveLength(2);
  key("{", true);
  expect(host().dataset.id).toBe(split);
  key("{", true);
  expect(host().dataset.id).toBe(first);
  key("{", true);
  expect(host().dataset.id).toBe(next);
  fireEvent.keyDown(screen.getByRole("button", { name: "Terminal actions" }), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("menuitem", { name: /Next terminal/ }));
  await waitFor(() => expect(host().dataset.id).toBe(first));
  expect(close).not.toHaveBeenCalled();
});

it("keeps Ctrl+D, Ctrl+N and composing keys in the shell and cycles via Ctrl+Alt+bracket off Mac", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "Linux" });
  const store = useTerminalStore.getState();
  const first = store.newTab("c1", "/one");
  const second = store.newTab("c1", "/two");
  await open("/one");
  const press = (key: string, altKey = false, isComposing = false) =>
    fireEvent.keyDown(document.querySelector(".terminal-host")!, {
      key,
      ctrlKey: true,
      altKey,
      isComposing,
    });
  expect(press("d")).toBe(true);
  expect(press("n")).toBe(true);
  expect(press("]", true, true)).toBe(true);
  expect(useTerminalStore.getState().activeByChat.c1).toBe(second);
  expect(press("]", true)).toBe(false);
  expect(useTerminalStore.getState().activeByChat.c1).toBe(first);
  expect(tabs()).toHaveLength(2);
});
