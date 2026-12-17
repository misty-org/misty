import { useRef } from "react";
import type { Terminal } from "@xterm/xterm";
import { TooltipProvider } from "@misty/ui";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import { QuickCommandsButton, ShellQuickCommands } from "./ShellQuickCommands";
import { useQuickPrompt } from "./QuickPrompt";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { useTerminalSurface } from "./terminal_surface";
import {
  commandOwner,
  isSource,
  readCommands,
  stageCommand,
  updateCommands,
} from "./quick_commands";
import { useShellShortcuts } from "./shell_shortcuts";

const env = vi.hoisted(() => ({
  account: "me",
  window: "window",
  profile: "profile",
  space: "space",
  generation: 1,
  ready: true,
  opened: vi.fn(),
  inventory: vi.fn(),
  close: vi.fn(),
  write: vi.fn(),
  paste: vi.fn(),
  copy: vi.fn(),
  input: () => {},
  cwd: () => {},
  parse: () => {},
  line: "$ ",
  shortcut: false,
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "mock-invalid",
  isAPISessionTransitioning: () => false,
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  isSignedIn: () => true,
  agentAccountId: () => env.account,
}));
vi.mock("@/features/app-windows", () => ({
  currentWindowId: () => env.window,
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  useProfileWindowStore: { subscribe: () => () => {} },
  onSpaceWindowSwitch: () => () => {},
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutLabel: () => "",
  claimShortcuts: () => () => {},
  shortcutBindingMatches: (id: string, e: KeyboardEvent) =>
    env.shortcut && id === "tab.openQuickCommandsMenu" && e.code === "KeyQ" && e.metaKey,
}));
vi.mock("./terminal_api", () => ({
  terminalAPI: { open: env.opened, modeTabs: env.inventory, write: env.write, close: env.close },
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: vi.fn() }));
const scope = JSON.stringify(["me", "profile", "window", "space"]);
const chat = modeTerminalKey(scope);
const exact = "  printf '%s' \"$PWD\"  ";
const row = { id: "demo", label: "Print", command: exact };
const active = () => useTerminalStore.getState().activeByChat[chat];
beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(env, {
    account: "me",
    window: "window",
    profile: "profile",
    space: "space",
    ready: true,
    line: "$ ",
    shortcut: false,
  });
  env.generation++;
  env.opened.mockResolvedValue(undefined);
  env.close.mockResolvedValue(undefined);
  env.copy.mockResolvedValue(undefined);
  env.inventory.mockImplementation(async () => [
    { id: active(), folder: "", running: true, shown: true },
  ]);
  useTerminalSurface.setState({ [scope]: { view: "shells" } }, true);
  useTerminalStore.setState({
    tabsByChat: { [chat]: [{ id: "existing", folder: "/checkout" }] },
    activeByChat: { [chat]: "existing" },
  });
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: env.copy },
  });
});
afterEach(cleanup);

function Pane({ id }: { id: string }) {
  const host = useRef<HTMLDivElement>(null);
  const disposable = { dispose: () => {} };
  const shell = useRef({
    get modes() {
      return { bracketedPasteMode: env.ready };
    },
    buffer: {
      active: {
        type: "normal",
        baseY: 0,
        cursorY: 0,
        cursorX: 2,
        getLine: () => ({ translateToString: (trim: boolean) => (trim ? "" : env.line) }),
      },
    },
    hasSelection: () => false,
    onData: (fn: () => void) => {
      env.input = fn;
      return disposable;
    },
    onWriteParsed: (fn: () => void) => {
      env.parse = fn;
      return disposable;
    },
    parser: {
      registerOscHandler: (id: number, fn: () => void) => {
        if (id === 7) env.cwd = fn;
        return disposable;
      },
    },
    paste: env.paste,
    focus: vi.fn(),
  } as unknown as Terminal);
  useShellShortcuts(host, shell, true, { projected: false, close: vi.fn() });
  const stage = useQuickPrompt(id, host, shell, true);
  return (
    <div data-terminal-pane={id} data-focused="true">
      {stage}
      <div tabIndex={0} ref={host} data-testid="host" />
    </div>
  );
}
function View() {
  const id = useTerminalStore((s) => s.activeByChat[chat]);
  return (
    <TooltipProvider>
      <ShellQuickCommands scope={scope} blocked={false}>
        <QuickCommandsButton />
        <Pane key={id} id={id} />
      </ShellQuickCommands>
    </TooltipProvider>
  );
}
const menu = () => fireEvent.click(screen.getByRole("button", { name: "Quick Commands" }));
const insert = () => fireEvent.click(screen.getByText("Insert without running"));
function save() {
  const owner = commandOwner(scope)!;
  const list = updateCommands(owner, readCommands(owner), row)!;
  return { owner, list };
}
async function stage() {
  save();
  render(<View />);
  menu();
  fireEvent.click(screen.getByText("Open private tab"));
  await screen.findByText("Insert without running");
}
it("routes an assigned key and inserts only the exact reviewed line into a fresh local shell", async () => {
  env.shortcut = true;
  render(<View />);
  const node = screen.getByTestId("host");
  node.focus();
  expect(fireEvent.keyDown(node, { key: "q", code: "KeyQ", metaKey: true })).toBe(false);
  fireEvent.click(screen.getByText("Add command"));
  fireEvent.change(screen.getByLabelText("Command name"), { target: { value: "Print" } });
  fireEvent.change(screen.getByLabelText("Command text"), { target: { value: exact } });
  fireEvent.click(screen.getByText("Save command"));
  expect(env.opened).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Open private tab"));
  await screen.findByText("Insert without running");
  expect(active()).toMatch(/^mode-terminal-scratch-/);
  expect(env.opened).toHaveBeenCalledExactlyOnceWith(active(), "", 100, 30, false, false, scope);
  insert();
  expect(env.paste).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("checkbox"));
  insert();
  insert();
  await waitFor(() => expect(env.paste).toHaveBeenCalledExactlyOnceWith(exact));
  expect(env.inventory).toHaveBeenCalledExactlyOnceWith(scope);
  expect(env.write).not.toHaveBeenCalled();
  expect(env.copy).not.toHaveBeenCalled();
  expect(JSON.stringify([localStorage, sessionStorage])).not.toContain("printf");
});
it("offers explicit copying if bracketed paste isn't available", async () => {
  env.ready = false;
  await stage();
  insert();
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(env.copy).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Copy command"));
  expect(env.copy).toHaveBeenCalledExactlyOnceWith(exact);
  expect(env.paste).not.toHaveBeenCalled();
});
it.each(["input", "cwd", "prompt", "pane", "account", "window", "space", "session", "inventory"])(
  "refuses delayed insertion on changed %s",
  async (change) => {
    const gate = deferred<unknown[]>();
    env.inventory.mockReturnValueOnce(gate.promise);
    await stage();
    const id = active();
    fireEvent.click(screen.getByRole("checkbox"));
    insert();
    act(() => {
      if (change === "input") env.input();
      if (change === "cwd") env.cwd();
      if (change === "prompt") {
        env.line = "> ";
        env.parse();
      }
      if (change === "pane") {
        useTerminalStore.getState().selectTab(chat, "existing");
        useTerminalStore.getState().selectTab(chat, id);
      }
      if (change === "account") env.account = "other";
      if (change === "window") env.window = "other";
      if (change === "space") env.space = "other";
      if (change === "session") env.generation++;
    });
    await act(async () =>
      gate.resolve([
        { id, folder: change === "inventory" ? "/unexpected" : "", running: true, shown: true },
      ]),
    );
    expect(env.paste).not.toHaveBeenCalled();
    expect(env.write).not.toHaveBeenCalled();
  },
);
it("rejects stale CRUD or a stale source and keeps commands scoped to the selected folder", async () => {
  const { owner, list } = save();
  expect(updateCommands(owner, list, { ...row, label: "New" })?.commands[0].label).toBe("New");
  expect(updateCommands(owner, list, row)).toBeUndefined();
  useTerminalStore.getState().reopenTab(chat, "other", "/other");
  expect(isSource(owner)).toBe(false);
  expect(readCommands(commandOwner(scope)!).commands).toHaveLength(0);
  expect(await stageCommand(owner, list.commands[0], () => true)).toBeUndefined();
  expect(env.opened).not.toHaveBeenCalled();
});
it("retires only its own unused shell after switching source panes during launch", async () => {
  const gate = deferred<void>();
  env.opened.mockReturnValueOnce(gate.promise);
  const { owner, list } = save();
  const next = stageCommand(owner, list.commands[0], () => true);
  useTerminalStore.getState().reopenTab(chat, "other", "/other");
  useTerminalStore.getState().selectTab(chat, "existing");
  gate.resolve();
  expect(await next).toBeUndefined();
  expect(env.close).toHaveBeenCalledExactlyOnceWith(env.opened.mock.calls[0][0]);
  expect(active()).toBe("existing");
});
