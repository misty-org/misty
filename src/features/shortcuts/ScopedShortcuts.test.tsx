import { useRef } from "react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ModelPicker } from "@misty/ui";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { useComposerStopShortcut } from "@/features/agents/conversations/composer/use_composer_stop_shortcut";
import { dispatchShortcutEvent, registerShortcutHandler } from "./Runtime";
import { registerModelShortcuts, registerShortcutSurface } from "./shortcut_surface";

const platform = vi.hoisted(() => ({ current: "macos" as "macos" | "windows" }));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/shared/shortcuts/bindings", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  detectShortcutPlatform: () => platform.current,
}));

const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const dispose: Array<() => void> = [];
beforeEach(() => {
  platform.current = "macos";
  window.addEventListener("keydown", dispatch, true);
  useSettingsStore.setState({
    shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides: [] }),
  });
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  for (const remove of dispose.splice(0)) remove();
  cleanup();
  useSettingsStore.setState({ shortcuts: null });
  delete document.documentElement.dataset.shortcutCapture;
});

function Draft({ stop }: { stop?: () => void }) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const shortcut = useComposerStopShortcut(ref, stop);
  return <textarea ref={ref} onKeyDown={shortcut.onKeyDown} />;
}
const escape = { key: "Escape", code: "Escape" };
it("stops only the focused empty draft and keeps Escape for other layers and editing", () => {
  const stop = vi.fn(),
    other = vi.fn();
  const { rerender } = render(
    <>
      <Draft stop={other} />
      <Draft stop={stop} />
    </>,
  );
  const field = screen.getAllByRole("textbox")[1];
  fireEvent.keyDown(field, escape);
  field.focus();
  for (const extra of [
    { repeat: true },
    { isComposing: true },
    { keyCode: 229 },
    { shiftKey: true },
  ]) {
    fireEvent.keyDown(field, { ...escape, ...extra });
  }
  fireEvent.change(field, { target: { value: " " } });
  fireEvent.keyDown(field, escape);
  fireEvent.change(field, { target: { value: "" } });
  const popup = document.createElement("div");
  document.body.append(popup);
  popup.setAttribute("role", "dialog");
  fireEvent.keyDown(field, escape);
  popup.removeAttribute("role");
  popup.dataset.mistyDictating = "";
  fireEvent.keyDown(field, escape);
  popup.remove();
  document.documentElement.dataset.shortcutCapture = "true";
  fireEvent.keyDown(field, escape);
  delete document.documentElement.dataset.shortcutCapture;
  field.dataset.tabKept = "";
  fireEvent.keyDown(field, escape);
  delete field.dataset.tabKept;
  expect(stop).not.toHaveBeenCalled();
  expect(fireEvent.keyDown(field, escape)).toBe(false);
  expect(stop).toHaveBeenCalledOnce();
  rerender(
    <>
      <Draft stop={other} />
      <Draft />
    </>,
  );
  fireEvent.keyDown(field, escape);
  expect(stop).toHaveBeenCalledOnce();
  expect(other).not.toHaveBeenCalled();
});
it("honors custom cancellation and unbinding without typing into the wrong tab", () => {
  const stop = vi.fn();
  render(<Draft stop={stop} />);
  const field = screen.getByRole("textbox");
  field.focus();
  const remap = (primary: string | null) =>
    useSettingsStore.setState({
      shortcuts: hydrateShortcutsSnapshot({
        path: "test",
        overrides: [{ commandId: "chat.stop_run", primary }],
      }),
    });
  remap("Cmd+Alt+X");
  const custom = { key: "x", code: "KeyX", metaKey: true, altKey: true };
  fireEvent.keyDown(field, escape);
  fireEvent.keyDown(document.body, custom);
  expect(stop).not.toHaveBeenCalled();
  fireEvent.keyDown(field, custom);
  expect(stop).toHaveBeenCalledOnce();
  remap(null);
  fireEvent.keyDown(field, custom);
  fireEvent.keyDown(field, escape);
  expect(stop).toHaveBeenCalledOnce();
});
it("uses the visible filtered model order, shields empty slots and releases workspace digits after close", async () => {
  Element.prototype.scrollIntoView = () => {};
  const pick = vi.fn(),
    tab = vi.fn();
  dispose.push(
    registerShortcutHandler("workspace.tab_1", tab),
    registerShortcutHandler("workspace.tab_2", tab),
  );
  render(
    <ModelPicker
      label="Model"
      models={[
        { value: "opus", label: "Opus", efforts: [] },
        { value: "fast", label: "Haiku", efforts: [], section: "more" },
      ]}
      value="opus"
      shown="Opus"
      effort=""
      efforts={[]}
      effortFor={() => ""}
      effortLabel={(e) => e}
      effortNote={() => undefined}
      onPick={pick}
      onEffort={vi.fn()}
      registerShortcuts={registerModelShortcuts}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: /Model/ }));
  const search = await screen.findByPlaceholderText("Search models");
  fireEvent.change(search, { target: { value: "Haiku" } });
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  const one = { key: "1", code: "Digit1", metaKey: true };
  fireEvent.keyDown(search, { ...one, repeat: true });
  fireEvent.keyDown(search, { key: "2", code: "Digit2", metaKey: true });
  expect(pick).not.toHaveBeenCalled();
  fireEvent.keyDown(search, one);
  expect(pick).toHaveBeenCalledWith("fast", "");
  expect(tab).not.toHaveBeenCalled();
  fireEvent.keyDown(document.body, one);
  expect(tab).toHaveBeenCalledOnce();
});
it("scopes metric and period keys to the dashboard, excluding fields, hidden layers and nested menus", () => {
  const action = vi.fn();
  render(
    <section role="dialog">
      <button data-state="closed">Tokens</button>
      <input />
      <div role="menu">Menu</div>
    </section>,
  );
  const dialog = screen.getByRole("dialog");
  const button = screen.getByRole("button");
  dispose.push(
    registerShortcutSurface(dialog, {
      scope: "tool:usage",
      actions: new Map(
        ["usage.tokens", "usage.period.day", "usage.period.month"].map((key) => [key, action]),
      ),
    }),
  );
  const metric = { key: "t", code: "KeyT" };
  const day = { key: "!", code: "Digit1", metaKey: true, shiftKey: true };
  for (const target of [document.body, screen.getByRole("textbox"), screen.getByRole("menu")]) {
    fireEvent.keyDown(target, metric);
    fireEvent.keyDown(target, day);
  }
  dialog.dataset.state = "closed";
  fireEvent.keyDown(button, metric);
  dialog.dataset.state = "open";
  fireEvent.keyDown(button, { ...metric, isComposing: true });
  fireEvent.keyDown(button, { ...day, code: "Digit3" });
  expect(action).not.toHaveBeenCalled();
  fireEvent.keyDown(button, metric);
  fireEvent.keyDown(button, day);
  fireEvent.keyDown(button, { key: "3", code: "Digit3", metaKey: true, altKey: true });
  expect(action).toHaveBeenCalledTimes(3);
});
it("uses Control for Windows, keeps the terminal untouched and respects existing assignments", () => {
  platform.current = "windows";
  const open = vi.fn(),
    month = vi.fn(),
    choose = vi.fn(),
    user = vi.fn();
  const hydrate = (overrides: { commandId: string; primary: string }[]) =>
    useSettingsStore.setState({ shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides }) });
  hydrate([]);
  render(
    <>
      <div className="xterm">Terminal</div>
      <input />
      <section role="dialog">Usage</section>
    </>,
  );
  const input = screen.getByRole("textbox");
  const dashboard = screen.getByRole("dialog");
  dispose.push(
    registerShortcutHandler("usage.open", open),
    registerModelShortcuts(input, choose),
    registerShortcutHandler("workspace.tab_1", user),
    registerShortcutSurface(dashboard, {
      scope: "tool:usage",
      actions: new Map([["usage.period.month", month]]),
    }),
  );
  const ctrlU = { key: "u", code: "KeyU", ctrlKey: true };
  fireEvent.keyDown(screen.getByText("Terminal"), ctrlU);
  fireEvent.keyDown(input, ctrlU);
  expect(open).not.toHaveBeenCalled();
  fireEvent.keyDown(document.body, ctrlU);
  expect(open).toHaveBeenCalledOnce();
  fireEvent.keyDown(dashboard, { key: "#", code: "Digit3", ctrlKey: true, shiftKey: true });
  expect(month).toHaveBeenCalledOnce();
  const digit = { key: "1", code: "Digit1", ctrlKey: true };
  fireEvent.keyDown(input, digit);
  expect(choose).toHaveBeenCalledExactlyOnceWith(0);
  expect(user).not.toHaveBeenCalled();
  hydrate([{ commandId: "workspace.tab_1", primary: "Ctrl+1" }]);
  fireEvent.keyDown(input, digit);
  expect(choose).toHaveBeenCalledOnce();
  expect(user).toHaveBeenCalledOnce();
});

it("cycles eligible provider filters inside a comparison, clears search and keeps the original instance key for selection", async () => {
  Element.prototype.scrollIntoView = () => {};
  const change = vi.fn(),
    tab = vi.fn();
  dispose.push(registerShortcutHandler("workspace.next_local", tab));
  render(
    <ModelPicker
      label="Comparison"
      comparisonOnly
      models={[
        { provider: "Codex", value: "codex-agent:one", label: "Oak", efforts: [] },
        { provider: "Claude Code", value: "claude-agent:one", label: "Pine", efforts: [] },
        { provider: "Codex", value: "codex-agent:two", label: "Ash", efforts: [] },
      ]}
      value=""
      shown="Select"
      effort=""
      efforts={[]}
      onPick={vi.fn()}
      effortFor={() => ""}
      effortLabel={(v) => v}
      onEffort={vi.fn()}
      onToggleModel={change}
      registerShortcuts={registerModelShortcuts}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: /Comparison/ }));
  const search = (await screen.findByPlaceholderText("Search models")) as HTMLInputElement;
  fireEvent.change(search, { target: { value: "Pine" } });
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  const cycle = (direction: string, extra: KeyboardEventInit = {}) =>
    fireEvent.keyDown(search, {
      key: direction,
      code: direction,
      metaKey: true,
      shiftKey: true,
      ...extra,
    });
  cycle("ArrowDown");
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(2));
  expect(search.value).toBe("");
  expect(screen.getByRole("status").textContent).toBe("Codex");
  cycle("ArrowDown", { repeat: true });
  expect(screen.getByRole("status").textContent).toBe("Codex");
  cycle("ArrowUp");
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(3));
  cycle("ArrowUp");
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  expect(change).not.toHaveBeenCalled();
  expect(tab).not.toHaveBeenCalled();
  fireEvent.keyDown(search, { key: "1", code: "Digit1", metaKey: true });
  expect(change).toHaveBeenCalledExactlyOnceWith("claude-agent:one");
});
