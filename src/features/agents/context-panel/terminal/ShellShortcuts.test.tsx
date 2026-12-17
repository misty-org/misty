import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useRef } from "react";
import type { Terminal } from "@xterm/xterm";
import { useSettingsStore } from "@/features/settings";
import { terminalCommands } from "@/shared/shortcuts/terminal_commands";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import { deferred } from "@/tests/deferred";
import { api } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { receiveTerminalState } from "./terminal_live";
import { useShellShortcuts } from "./shell_shortcuts";

function bindings(assign: Record<string, string> = {}, mac = true) {
  useSettingsStore.setState({
    shortcuts: {
      detectedPlatform: mac ? "macos" : "windows",
      commandDefinitions: terminalCommands,
      configPath: "",
      overrides: [],
      effectiveBindings: Object.entries(assign).map(([commandId, primary]) => ({
        commandId,
        primary,
        alternate: null,
        primarySource: "user",
        alternateSource: "default",
      })),
    },
  });
}
const clipboard = () => {
  const writes = {
    writeText: vi.fn(async (_text: string) => {}),
    readText: vi.fn(async () => "text"),
  };
  vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel", clipboard: writes });
  return writes;
};
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  useSettingsStore.setState({ shortcuts: null });
});
const data = {
  engine: "codex",
  sessionId: "provider-id",
  title: "Session",
  messages: [{ role: "user", text: "Question" }],
};
async function local() {
  const view = render(<ModeTerminal floating scope="one" />);
  fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
  const host = await screen.findByText(/Attached to/);
  const id = api.open.mock.calls[0]![0];
  const live = {
    id,
    agent: "codex",
    state: "working" as const,
    title: "original",
    customLabel: "review",
  };
  api.chat.mockResolvedValue(data);
  await act(async () => receiveTerminalState(live));
  return { host, view, live };
}

it("toggles the verified chat on its actual pane, routes back from the cover and never relaunches", async () => {
  bindings();
  const { host, live } = await local();
  const shortcut = { key: "й", code: "KeyJ", metaKey: true, shiftKey: true };
  const launchChat = vi.fn();
  const off = registerShortcutHandler("app.open_chat", launchChat);
  const runtime = (event: KeyboardEvent) => dispatchShortcutEvent(event);
  window.addEventListener("keydown", runtime, true);
  try {
    expect(fireEvent.keyDown(host, shortcut)).toBe(false);
    expect(screen.getByText("Question")).toBeTruthy();
    const back = screen.getByRole("button", { name: "Back to terminal" });
    expect(document.activeElement).toBe(back);
    expect(fireEvent.keyDown(back, { ...shortcut, repeat: true })).toBe(false);
    expect(screen.getByText("Question")).toBeTruthy();
    expect(fireEvent.keyDown(back, shortcut)).toBe(false);
    expect(screen.queryByText("Question")).toBeNull();
    expect(launchChat).not.toHaveBeenCalled();
    act(() => receiveTerminalState({ ...live, state: "blocked" }));
    fireEvent.keyDown(host, shortcut);
    expect(screen.queryByText("Question")).toBeNull();
    expect(launchChat).toHaveBeenCalledOnce();
  } finally {
    window.removeEventListener("keydown", runtime, true);
    off();
  }
  expect(api.open).toHaveBeenCalledOnce();
  expect(api.close).not.toHaveBeenCalled();
});

it("copies the freshly verified provider ID and clears a title through its scoped host API", async () => {
  bindings({ "terminal.copySessionId": "Cmd+F9", "terminal.clearPaneTitle": "Cmd+F8" });
  const { writeText } = clipboard();
  const { host, live } = await local();
  api.label.mockResolvedValue(undefined);
  expect(fireEvent.keyDown(host, { key: "F8", metaKey: true })).toBe(false);
  expect(api.label).toHaveBeenCalledExactlyOnceWith("one", live.id, "");
  expect(fireEvent.keyDown(host, { key: "F9", metaKey: true })).toBe(false);
  await waitFor(() => expect(writeText).toHaveBeenCalledExactlyOnceWith("provider-id"));
  expect(api.chat).toHaveBeenCalledTimes(2);
  expect(api.chat).toHaveBeenLastCalledWith("one", live.id);
  expect(fireEvent.keyDown(host, { key: "F9", metaKey: true, repeat: true })).toBe(false);
  expect(writeText).toHaveBeenCalledOnce();
  fireEvent.keyDown(screen.getByRole("button", { name: "Terminal actions" }), { key: "Enter" });
  expect(await screen.findByRole("menuitem", { name: /Clear pane title/ })).toBeTruthy();
  expect(screen.getByRole("menuitem", { name: /Show saved chat/ })).toBeTruthy();
  fireEvent.click(screen.getByRole("menuitem", { name: /Copy session ID/ }));
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(2));
  expect(api.close).not.toHaveBeenCalled();
});

it.each(["different ID", "blocked", "new scope", "denied"])(
  "keeps the clipboard untouched after %s",
  async (reason) => {
    bindings({ "terminal.copySessionId": "Cmd+F9" });
    const { writeText } = clipboard();
    const { host, live, view } = await local();
    const check = deferred<typeof data | null>();
    api.chat.mockReturnValueOnce(check.promise);
    fireEvent.keyDown(host, { key: "F9", metaKey: true });
    expect(api.chat).toHaveBeenCalledTimes(2);
    if (reason === "blocked") act(() => receiveTerminalState({ ...live, state: "blocked" }));
    if (reason === "new scope") view.rerender(<ModeTerminal floating scope="two" />);
    await act(async () =>
      check.resolve(
        reason === "denied"
          ? null
          : reason === "different ID"
            ? { ...data, sessionId: "other" }
            : data,
      ),
    );
    expect(writeText).not.toHaveBeenCalled();
  },
);

it("does not repeat a pane close or close the workspace tab without confirming", async () => {
  bindings();
  const { host } = await local();
  api.confirm.mockResolvedValue(false);
  expect(fireEvent.keyDown(host, { key: "w", metaKey: true })).toBe(false);
  expect(fireEvent.keyDown(host, { key: "w", metaKey: true, repeat: true })).toBe(false);
  expect(api.confirm).toHaveBeenCalledOnce();
  expect(api.close).not.toHaveBeenCalled();
});

function surface() {
  const actions = {
    split: vi.fn(),
    toggleNativeChat: vi.fn(),
    clearTitle: vi.fn(),
    copySessionId: vi.fn(),
    cycle: vi.fn(),
    rename: vi.fn(),
    zoom: vi.fn(),
    equalize: vi.fn(),
  };
  const term = {
    selectAll: vi.fn(),
    clear: vi.fn(),
    getSelection: vi.fn(() => ""),
    paste: vi.fn(),
  };
  const find = vi.fn();
  function Fixture() {
    const host = useRef<HTMLDivElement>(null);
    const ref = useRef(term as unknown as Terminal);
    useShellShortcuts(host, ref, true, {
      projected: false,
      paneActions: actions,
      close: vi.fn(),
      find,
    });
    return (
      <div ref={host}>
        <textarea aria-label="terminal" />
      </div>
    );
  }
  const view = render(<Fixture />);
  const field = screen.getByLabelText("terminal");
  field.focus();
  return { term, actions, find, view, field };
}

it("routes a native input-source shortcut through the OS only, including repeat and release", () => {
  bindings({ "terminal.switchInputSource": "Ctrl+Space" });
  const { field } = surface();
  const receiver = vi.fn();
  for (const type of ["keydown", "keypress", "keyup"]) field.addEventListener(type, receiver);
  const key = { key: " ", code: "Space", ctrlKey: true };
  expect(fireEvent.keyDown(field, key)).toBe(true);
  expect(fireEvent.keyDown(field, { ...key, repeat: true })).toBe(true);
  expect(fireEvent.keyPress(field, { ...key, charCode: 32 })).toBe(true);
  expect(fireEvent.keyUp(field, { ...key, ctrlKey: false })).toBe(true);
  expect(receiver).not.toHaveBeenCalled();
  expect(fireEvent.keyDown(field, { ...key, ctrlKey: false })).toBe(true);
  expect(receiver).toHaveBeenCalledOnce();
});

it("offers both non-Mac chat keys and all layout, search and clipboard actions on Shells only", async () => {
  bindings(
    {
      "terminal.clear": "Ctrl+F9",
      "terminal.equalizePaneSizes": "Ctrl+F8",
      "terminal.setTitle": "Ctrl+F7",
    },
    false,
  );
  const { writeText, readText } = clipboard();
  const { term, actions, find, field } = surface();
  const press = (key: string, shiftKey = false) =>
    fireEvent.keyDown(field, { key, ctrlKey: true, shiftKey });
  expect(press("c")).toBe(true);
  expect(press("w")).toBe(true);
  expect(press("f")).toBe(true);
  expect(writeText).not.toHaveBeenCalled();
  term.getSelection.mockReturnValue("selected");
  expect(press("c")).toBe(false);
  expect(writeText).toHaveBeenCalledExactlyOnceWith("selected");
  press("A", true);
  press("F", true);
  press("F7");
  press("F8");
  press("F9");
  expect(term.selectAll).toHaveBeenCalledOnce();
  expect(find).toHaveBeenCalledOnce();
  expect(actions.rename).toHaveBeenCalledOnce();
  expect(actions.equalize).toHaveBeenCalledOnce();
  expect(term.clear).toHaveBeenCalledOnce();
  press("F11", true);
  press("J", true);
  expect(actions.toggleNativeChat).toHaveBeenCalledTimes(2);
  press("D", true);
  fireEvent.keyDown(field, { key: "D", altKey: true, shiftKey: true });
  expect(actions.split.mock.calls).toEqual([["horizontal"], ["vertical"]]);
  press("Enter", true);
  expect(actions.zoom).toHaveBeenCalledOnce();
  press("V", true);
  await waitFor(() => expect(term.paste).toHaveBeenCalledExactlyOnceWith("text"));
  const late = deferred<string>();
  readText.mockReturnValueOnce(late.promise);
  fireEvent.keyDown(field, { key: "Insert", shiftKey: true });
  field.blur();
  await act(async () => late.resolve("late"));
  expect(readText).toHaveBeenCalledTimes(2);
  expect(term.paste).toHaveBeenCalledOnce();
});

it("leaves ime, hidden surfaces and shortcut capture alone", () => {
  bindings();
  const { field, actions } = surface();
  const key = { key: "D", code: "KeyD", metaKey: true, shiftKey: true };
  for (const flag of [{ isComposing: true }, { keyCode: 229 }, { modifierAltGraph: true }]) {
    expect(fireEvent.keyDown(field, { ...key, ...flag })).toBe(true);
  }
  document.documentElement.dataset.shortcutCapture = "true";
  try {
    expect(fireEvent.keyDown(field, key)).toBe(true);
  } finally {
    delete document.documentElement.dataset.shortcutCapture;
  }
  field.hidden = true;
  field.parentElement!.hidden = true;
  expect(fireEvent.keyDown(field, key)).toBe(true);
  expect(actions.split).not.toHaveBeenCalled();
});

it("reserves Cmd+V for a trusted paste event without asking to read the clipboard", () => {
  bindings();
  const { readText } = clipboard();
  const { field, term } = surface();
  const receive = vi.fn();
  field.addEventListener("keydown", receive);
  expect(fireEvent.keyDown(field, { key: "v", code: "KeyV", metaKey: true })).toBe(true);
  expect(receive).not.toHaveBeenCalled();
  expect(term.paste).not.toHaveBeenCalled();
  expect(readText).not.toHaveBeenCalled();
});
