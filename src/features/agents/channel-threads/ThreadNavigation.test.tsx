import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { useThreadNavigation } from "./ThreadNavigation";
import { useThreadStore } from "./thread_store";
import { useThreadUnread } from "./thread_read";
import type { AgentThreadRow } from "./thread_types";

const env = vi.hoisted(() => ({
  account: "me",
  space: "space",
  generation: 0,
  project: "project",
  profile: "profile",
  shown: true,
  go: vi.fn(),
  pop: vi.fn(),
  notice: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => env.account }));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => env.shown,
  currentWindowId: () => "window",
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
}));
vi.mock("./thread_window", () => ({ returningThread: () => false, switchThreadWindow: env.pop }));
vi.mock("./thread_actions", () => ({ threadTitleOf: (title: string) => title || "New thread" }));
vi.mock("./thread_store", async () => {
  const { create } = await import("zustand");
  return { useThreadStore: create(() => ({ channels: {}, threads: {} })) };
});
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: env.notice }));
const place = {
  spaceId: "space",
  projectId: "project",
  channelId: "channel",
  threadId: "one",
  agentId: "agent",
};
function row(id: string, day: number) {
  return {
    id,
    space_id: "space",
    conversation_id: "channel",
    last_seq: 3,
    read_seq: 3,
    title: id,
    updated_at: "2026-01-0" + day,
  } as AgentThreadRow;
}
let rows: AgentThreadRow[];
function setRows() {
  const channel = {
    loaded: true,
    place,
    threads: rows,
    titles: {},
    referenceSession: { accountId: "me", generation: env.generation },
  };
  useThreadStore.setState({ channels: { channel }, threads: {} });
}
const field = () => screen.getByRole("textbox");
function Frame({ id = "one", terminal = false }: { id?: string; terminal?: boolean }) {
  const root = useRef<HTMLDivElement>(null);
  const navigation = useThreadNavigation({
    account: "me",
    place: { ...place, threadId: id },
    title: "Channel",
    enabled: true,
    root,
    onOpen: env.go,
  });
  const unread = useThreadUnread();
  return (
    <TooltipProvider>
      <div ref={root} className={terminal ? "xterm" : undefined}>
        <textarea aria-label="Message" defaultValue="Keep me" />
        {navigation.actions.map((a) => (
          <button key={a.id} onClick={a.onSelect}>
            {a.label}
          </button>
        ))}
        <span>{unread(rows[0], env.project) ? "Unread" : "Read"}</span>
      </div>
      {navigation.dialog}
    </TooltipProvider>
  );
}
const send = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const bind = (overrides: { commandId: string; primary: string | null }[] = []) =>
  useSettingsStore.setState({ shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides }) });
beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  Object.assign(env, {
    account: "me",
    space: "space",
    generation: env.generation + 1,
    project: "project",
    profile: "profile",
    shown: true,
  });
  rows = [row("one", 1), row("two", 3), row("three", 2)];
  setRows();
  bind();
  window.addEventListener("keydown", send, true);
});
afterEach(() => {
  cleanup();
  window.removeEventListener("keydown", send, true);
  useSettingsStore.setState({ shortcuts: null });
  vi.useRealTimers();
});
const key = (opts: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement!, {
    key: "`",
    code: "Backquote",
    ctrlKey: true,
    ...opts,
  });
const release = () => fireEvent.keyUp(document.activeElement!, { key: "Control" });
const wait = (time = 200) => act(() => vi.advanceTimersByTime(time));
it("switches on a tap and preserves drafts and workspace tab keys", () => {
  render(<Frame />);
  field().focus();
  expect(key({ key: "Tab", code: "Tab" })).toBe(true);
  expect(key()).toBe(false);
  wait(199);
  expect(screen.queryByRole("dialog")).toBeNull();
  release();
  wait();
  expect(env.go).toHaveBeenCalledExactlyOnceWith("two");
  expect((field() as HTMLTextAreaElement).value).toBe("Keep me");
  expect(screen.queryByRole("dialog")).toBeNull();
});
it("holds for preview and cycles by visit order", () => {
  const view = render(<Frame id="two" />);
  view.rerender(<Frame id="three" />);
  view.rerender(<Frame />);
  field().focus();
  key();
  wait();
  expect(screen.getByRole("dialog")).toBeTruthy();
  expect(env.go).not.toHaveBeenCalled();
  key();
  release();
  expect(env.go).toHaveBeenCalledExactlyOnceWith("two");
});
it("cycles backwards and accepts a click", () => {
  render(<Frame />);
  field().focus();
  key({ shiftKey: true });
  wait();
  fireEvent.click(screen.getByText("two"));
  expect(env.go).toHaveBeenCalledExactlyOnceWith("two");
});
it.each([
  "escape",
  "pointer",
  "focus",
  "blur",
  "thread",
  "project",
  "account",
  "session",
  "space",
  "removed",
  "profile",
  "hidden",
  "shortcut",
])("cancels for %s", (reason) => {
  const view = render(<Frame />);
  field().focus();
  key();
  switch (reason) {
    case "escape":
      key({ key: "Escape", code: "Escape" });
      break;
    case "pointer":
      fireEvent.pointerDown(document.body);
      break;
    case "focus":
      field().blur();
      break;
    case "blur":
      fireEvent.blur(window);
      break;
    case "account":
      env.account = "other";
      break;
    case "profile":
      env.profile = "other";
      break;
    case "session":
      env.generation++;
      break;
    case "space":
      env.space = "other";
      break;
    case "hidden":
      env.shown = false;
      view.rerender(<Frame />);
      break;
    case "removed":
      rows.splice(1, 1);
      break;
    case "thread":
      view.rerender(<Frame id="three" />);
      break;
    case "project":
      useThreadStore.getState().channels.channel.place = { ...place, projectId: "another" };
      break;
    case "shortcut":
      document.documentElement.dataset.shortcutCapture = "true";
      break;
  }
  wait();
  release();
  delete document.documentElement.dataset.shortcutCapture;
  expect(env.go).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
});
it("respects remaps and never takes a terminal or composing event", () => {
  const view = render(<Frame terminal />);
  field().focus();
  expect(key()).toBe(true);
  view.rerender(<Frame />);
  field().focus();
  expect(key({ isComposing: true })).toBe(true);
  bind([
    { commandId: "thread.recent.previous", primary: "Cmd+Option+U" },
    { commandId: "thread.recent.next", primary: null },
  ]);
  expect(key()).toBe(true);
  key({ key: "u", code: "KeyU", ctrlKey: false, metaKey: true, altKey: true });
  expect(env.go).toHaveBeenCalledExactlyOnceWith("three");
});
it("keeps local read marks separate from receipts, projects, sessions and new messages", () => {
  const view = render(<Frame />);
  fireEvent.click(screen.getByText("Mark unread in this window"));
  expect(screen.getByText("Unread")).toBeTruthy();
  expect(rows[0].read_seq).toBe(3);
  env.project = "other";
  view.rerender(<Frame />);
  expect(screen.getByText("Read")).toBeTruthy();
  env.project = "project";
  view.rerender(<Frame />);
  fireEvent.click(screen.getByText("Mark read in this window"));
  expect(screen.getByText("Read")).toBeTruthy();
  rows[0].last_seq = 4;
  view.rerender(<Frame />);
  expect(screen.getByText("Unread")).toBeTruthy();
  fireEvent.click(screen.getByText("Mark read in this window"));
  expect(screen.getByText("Read")).toBeTruthy();
  env.generation++;
  view.rerender(<Frame />);
  expect(screen.getByText("Unread")).toBeTruthy();
});
it("allows a configured popout and read key only inside a live thread", () => {
  bind([
    { commandId: "thread.popout", primary: "Cmd+Option+U" },
    { commandId: "thread.toggleRead", primary: "Cmd+Option+Y" },
  ]);
  render(<Frame />);
  field().focus();
  key({ key: "y", code: "KeyY", ctrlKey: false, metaKey: true, altKey: true });
  expect(screen.getByText("Unread")).toBeTruthy();
  key({ key: "u", code: "KeyU", ctrlKey: false, metaKey: true, altKey: true });
  expect(env.pop).toHaveBeenCalledExactlyOnceWith("me", place, expect.any(Function));
  env.space = "other";
  expect(env.pop.mock.calls[0][2]()).toBe(false);
});
