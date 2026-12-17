import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Terminal, type IBufferRange } from "@xterm/xterm";
import { SearchAddon } from "@xterm/addon-search";
import { afterEach, expect, it, vi } from "vitest";
import { apiMocks, xtermMocks } from "./terminal_view.fixture";
import { TerminalFind } from "./TerminalFind";
import { TerminalView } from "./TerminalView";
import { clearTerminalSessionState } from "./sessions";
import { searchTerminal, terminalSearchColors, validTerminalQuery } from "./terminal_search";

const id = "mode-terminal-find";
afterEach(() => {
  cleanup();
  clearTerminalSessionState(id);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("navigates actual xterm matches in both directions and disposes the search on close", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
  const term = new Terminal({ allowProposedApi: true });
  // Headless xterm has no DOM selection service. Its actual buffer, parser,
  // search engine, decorations, result counts and events are still exercised.
  let selection: IBufferRange | undefined;
  vi.spyOn(term, "getSelection").mockReturnValue("");
  vi.spyOn(term, "getSelectionPosition").mockImplementation(() => selection);
  vi.spyOn(term, "select").mockImplementation((x, y, width) => {
    selection = { start: { x, y }, end: { x: x + width, y } };
  });
  vi.spyOn(term, "clearSelection").mockImplementation(() => {
    selection = undefined;
  });
  const dispose = vi.spyOn(SearchAddon.prototype, "dispose");
  const onClose = vi.fn();
  try {
    await new Promise<void>((resolve) => term.write("Alpha\r\nbeta\r\nalpha", resolve));
    const view = render(<TerminalFind term={term} onClose={onClose} />);
    const field = screen.getByLabelText("Find");
    expect(document.activeElement).toBe(field);
    fireEvent.change(field, { target: { value: "alpha" } });
    expect(screen.getByRole("status").textContent).toEqual("1/2");
    fireEvent.keyDown(field, { key: "Enter" });
    expect(selection?.start.y).toBe(2);
    expect(screen.getByRole("status").textContent).toEqual("2/2");
    fireEvent.keyDown(field, { key: "Enter", shiftKey: true });
    expect(selection?.start.y).toBe(0);
    fireEvent.keyDown(field, { key: "g", metaKey: true });
    expect(selection?.start.y).toBe(2);
    fireEvent.keyDown(field, { key: "G", metaKey: true, shiftKey: true });
    expect(selection?.start.y).toBe(0);
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(selection?.start.y).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Match case" }));
    expect(screen.getByRole("status").textContent).toBe("1/1");
    fireEvent.click(screen.getByRole("button", { name: "Match case" }));
    expect(screen.getByRole("status").textContent).toMatch(/\/2$/);
    await new Promise<void>((resolve) => term.write("\r\nalpha", resolve));
    await waitFor(() => expect(screen.getByRole("status").textContent).toMatch(/\/3$/));
    fireEvent.change(field, { target: { value: "absent" } });
    expect(screen.getByRole("status").textContent).toBe("0/0");
    fireEvent.change(field, { target: { value: "beta" } });
    expect(selection?.start.y).toBe(1);
    fireEvent.keyDown(field, { key: "Escape" });
    expect(onClose).toHaveBeenCalledOnce();
    view.unmount();
    expect(dispose).toHaveBeenCalledOnce();
    expect(selection).toBeUndefined();
  } finally {
    cleanup();
    term.dispose();
  }
});

it("caps UTF-8 query bytes and handles an incomplete pattern and narrow split", () => {
  const term = new Terminal({ allowProposedApi: true });
  const addon = new SearchAddon();
  term.loadAddon(addon);
  try {
    const options = { regex: true, decorations: terminalSearchColors() };
    expect(searchTerminal(addon, "foo(", options, false)).toBe(false);
    vi.spyOn(addon, "findNext").mockImplementation(() => {
      throw new Error("only accepts positive integers");
    });
    expect(searchTerminal(addon, "x", options, false)).toBe(false);
    expect(validTerminalQuery("🐈".repeat(512))).toBe(true);
    expect(validTerminalQuery("🐈".repeat(513))).toBe(false);
    expect(
      terminalSearchColors({ background: "#000", foreground: "rgb(255, 255, 255)" }),
    ).toMatchObject({ matchBackground: "#383838", activeMatchBackground: "#666666" });
  } finally {
    term.dispose();
  }
});

it.each([false, true])(
  "opens on the local keyboard, then restores xterm input focus (Shells=%s)",
  async (shell) => {
    vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
    apiMocks.open.mockClear();
    apiMocks.write.mockClear();
    render(
      <TerminalView
        id={id}
        cwd="/project"
        attachOnly={shell}
        modeScope={shell ? "one" : undefined}
        onCloseTab={vi.fn()}
      />,
    );
    await waitFor(() => expect(apiMocks.open).toHaveBeenCalledOnce());
    const host = screen.getByTestId("terminal-host");
    const term = xtermMocks.instances.at(-1)!;
    await waitFor(() => expect(host.classList.contains("invisible")).toBe(false));
    expect(fireEvent.keyDown(host, { key: "ArrowUp", metaKey: true })).toBe(false);
    expect(fireEvent.keyDown(host, { key: "ArrowDown", metaKey: true })).toBe(false);
    expect(term.scrollToTop).toHaveBeenCalledOnce();
    expect(term.scrollToBottom).toHaveBeenCalledOnce();
    expect(fireEvent.keyDown(host, { key: "f", ctrlKey: true })).toBe(true);
    expect(screen.queryByRole("search")).toBeNull();
    expect(fireEvent.keyDown(host, { key: "f", metaKey: true })).toBe(false);
    expect(screen.getByRole("search", { name: "Find in terminal" })).toBeTruthy();
    term.focus.mockClear();
    fireEvent.keyDown(screen.getByLabelText("Find"), { key: "Escape" });
    expect(term.focus).toHaveBeenCalledOnce();
    expect(screen.queryByRole("search")).toBeNull();
    expect(apiMocks.write).not.toHaveBeenCalled();
    expect(apiMocks.open).toHaveBeenCalledOnce();
  },
);

it("opens from a context menu and keeps the Find field focused after it closes", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "Linux" });
  render(<TerminalView id={id} cwd="/project" onCloseTab={vi.fn()} />);
  const host = screen.getByTestId("terminal-host");
  await waitFor(() => expect(host.classList.contains("invisible")).toBe(false));
  fireEvent.contextMenu(host);
  fireEvent.click(await screen.findByRole("menuitem", { name: /Find in terminal/ }));
  const input = await screen.findByLabelText("Find");
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  expect(document.activeElement).toBe(input);
  fireEvent.keyDown(input, { key: "Escape" });
  expect(fireEvent.keyDown(host, { key: "f", ctrlKey: true })).toBe(true);
  expect(fireEvent.keyDown(host, { key: "F", ctrlKey: true, shiftKey: true })).toBe(false);
  expect(screen.getByLabelText("Find")).toBeTruthy();
});

it("leaves native Herdr find and keyboard reporting untouched", async () => {
  vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
  apiMocks.claim.mockClear();
  const client = "tui-" + crypto.randomUUID();
  render(<TerminalView id={client} cwd="" attachOnly modeScope="one" onCloseTab={vi.fn()} />);
  const host = screen.getByTestId("terminal-host");
  await waitFor(() => expect(host.classList.contains("invisible")).toBe(false));
  expect(fireEvent.keyDown(host, { key: "f", metaKey: true })).toBe(true);
  expect(screen.queryByRole("search")).toBeNull();
  expect(apiMocks.claim).not.toHaveBeenCalled();
  clearTerminalSessionState(client);
});
