import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { apiMocks } from "./terminal_view.fixture";
import { TerminalContextMenu } from "./TerminalContextMenu";
import { TerminalView } from "./TerminalView";
import { clearTerminalSessionState } from "./sessions";

const left = { id: "mode-terminal-left", folder: "/left" };
const right = { id: "mode-terminal-right", folder: "" };
afterEach(() => {
  cleanup();
  clearTerminalSessionState(left.id);
  clearTerminalSessionState(right.id);
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it("does not launch a split on a replacement PTY after the menu opens", async () => {
  const terminal = () => ({ getSelection: () => "" }) as Terminal;
  let current = terminal();
  const split = vi.fn();
  render(
    <TerminalContextMenu
      cwd=""
      getTerminal={() => current}
      onCloseTab={vi.fn()}
      paneActions={{ split }}
    >
      <div>Original pane</div>
    </TerminalContextMenu>,
  );
  fireEvent.contextMenu(screen.getByText("Original pane"));
  const item = await screen.findByRole("menuitem", { name: "Split right" });
  current = terminal();
  fireEvent.click(item);
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  expect(split).not.toHaveBeenCalled();
});

it("keeps paired terminals free of local layout commands and their keyboard bindings", async () => {
  const peer = {
    ready: Promise.resolve(),
    release: vi.fn(),
    resize: vi.fn(async () => {}),
    input: vi.fn(async () => {}),
  };
  const split = vi.fn();
  render(
    <TerminalView
      id="paired-only"
      cwd=""
      attachOnly
      modeScope="one"
      onCloseTab={vi.fn()}
      paneActions={{ split }}
      connectPeer={() => peer}
    />,
  );
  const host = screen.getByTestId("terminal-host");
  await waitFor(() => expect(host.classList.contains("invisible")).toBe(false));
  fireEvent.contextMenu(host);
  await screen.findByRole("menu");
  expect(screen.queryByRole("menuitem", { name: "Split right" })).toBeNull();
  expect(screen.queryByRole("menuitem", { name: /Find in terminal/ })).toBeNull();
  expect(split).not.toHaveBeenCalled();
  expect(apiMocks.open).not.toHaveBeenCalled();
});

it("pastes only to the same visible terminal after a clipboard permission delay", async () => {
  let release!: (text: string) => void;
  const clipboard = {
    readText: vi.fn(
      () =>
        new Promise<string>((resolve) => {
          release = resolve;
        }),
    ),
  };
  vi.stubGlobal("navigator", { ...navigator, clipboard });
  const makeTerminal = () => ({
    getSelection: () => "",
    focus: vi.fn(),
    paste: vi.fn(),
    get element() {
      return screen.getByText("Pane with clipboard");
    },
  });
  const original = makeTerminal();
  const replacement = makeTerminal();
  let current = original;
  render(
    <TerminalContextMenu
      cwd=""
      getTerminal={() => current as unknown as Terminal}
      onCloseTab={vi.fn()}
    >
      <div>Pane with clipboard</div>
    </TerminalContextMenu>,
  );
  const paste = async () => {
    fireEvent.contextMenu(screen.getByText("Pane with clipboard"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Paste" }));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  };
  await paste();
  current = replacement;
  release("do not route");
  await Promise.resolve();
  expect(original.paste).not.toHaveBeenCalled();
  expect(replacement.paste).not.toHaveBeenCalled();
  await paste();
  release("terminal text");
  await waitFor(() => expect(replacement.paste).toHaveBeenCalledExactlyOnceWith("terminal text"));
  expect(replacement.focus).toHaveBeenCalledOnce();
});
