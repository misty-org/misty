import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { apiMocks } from "./terminal_view.fixture";
import { TerminalTiles } from "./TerminalTiles";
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

async function mount() {
  const events = {
    onFocus: vi.fn(),
    onSplit: vi.fn(),
    onClose: vi.fn(),
    onZoom: vi.fn(),
    onRename: vi.fn(),
    onEqualize: vi.fn(),
    onResize: vi.fn(),
    onExitCopyMode: vi.fn(),
  };
  const tiles = (focus: string, opening = false) => (
    <TerminalTiles
      {...events}
      scope="one"
      node={{ direction: "horizontal", ratio: 0.6, first: left, second: right }}
      panes={[left, right]}
      focus={focus}
      opening={opening}
      zoomed={false}
      copyPane={null}
    />
  );
  const view = render(tiles(left.id));
  const hosts = screen.getAllByTestId("terminal-host");
  await waitFor(() => expect(hosts.every((h) => !h.classList.contains("invisible"))).toBe(true));
  return {
    ...events,
    hosts,
    update: (id: string, opening?: boolean) => view.rerender(tiles(id, opening)),
  };
}

it("splits the original pane in its own folder when focus changes under the menu", async () => {
  const view = await mount();
  fireEvent.contextMenu(view.hosts[0]!);
  const down = await screen.findByRole("menuitem", { name: "Split down" });
  view.update(right.id);
  fireEvent.click(down);
  await waitFor(() => expect(view.onSplit).toHaveBeenCalledExactlyOnceWith("vertical", left));
  fireEvent.contextMenu(view.hosts[1]!);
  const beside = await screen.findByRole("menuitem", { name: "Split right" });
  view.update(left.id);
  fireEvent.click(beside);
  await waitFor(() => expect(view.onSplit).toHaveBeenLastCalledWith("horizontal", right));
  expect(view.onSplit).toHaveBeenCalledTimes(2);
  expect(view.onClose).not.toHaveBeenCalled();
  expect(apiMocks.write).not.toHaveBeenCalled();
});

it("dismisses the menu without changing layout and routes zoom, rename and equalize to the owner", async () => {
  const view = await mount();
  fireEvent.contextMenu(view.hosts[0]!);
  const menu = await screen.findByRole("menu");
  fireEvent.keyDown(menu, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  expect(view.onSplit).not.toHaveBeenCalled();
  expect(view.onZoom).not.toHaveBeenCalled();
  expect(view.onClose).not.toHaveBeenCalled();
  expect(view.onEqualize).not.toHaveBeenCalled();
  expect(view.onRename).not.toHaveBeenCalled();
  const select = async (index: number, name: string) => {
    fireEvent.contextMenu(view.hosts[index]!);
    fireEvent.click(await screen.findByRole("menuitem", { name }));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  };
  await select(1, "Zoom pane");
  await waitFor(() => expect(view.onZoom).toHaveBeenCalledExactlyOnceWith(right.id));
  await select(0, "Rename pane");
  await waitFor(() => expect(view.onRename).toHaveBeenCalledExactlyOnceWith(left.id));
  await select(1, "Equalize pane sizes");
  await waitFor(() => expect(view.onEqualize).toHaveBeenCalledOnce());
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
