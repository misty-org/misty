import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as ThreadOptions from "@/features/settings/thread_options";
import { openRouteEvent } from "@/shared/lib/open_route";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import { WorkbenchThreadsPage } from "./WorkbenchThreadsPage";

const host = vi.hoisted(() => ({
  account: "alice",
  profile: "work",
  space: "team",
  generation: 1,
  transition: false,
  locked: false,
  opened: vi.fn(),
  copy: vi.fn(),
  request: vi.fn(),
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  isAPISessionTransitioning: () => host.transition,
  isAPISignedOut: () => false,
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  currentProfile: () => ({ id: host.profile }),
  spaceWindow: () => ({ spaceId: host.space }),
}));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@/features/settings/thread_options", async (original) => {
  const options = await original<typeof ThreadOptions>();
  return {
    ...options,
    useThreadOptions: () => options.readThreadOptions({ group_sections: true }),
  };
});
vi.mock("./thread_archive", () => ({
  useArchiveScope: () => ({
    account: host.account,
    spaceId: host.space,
    key: JSON.stringify([host.account, host.profile, host.space]),
    personal: false,
  }),
  usePersonalArchive: () => ({}),
  useArchiveActions: () => ({ busy: () => host.locked }),
  archiveUnavailable: () => undefined,
}));
vi.mock("./share_links", async (original) => ({
  ...(await original<object>()),
  copyShareLink: host.copy,
}));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.request }));
vi.mock("@/features/agents", async () => {
  const { spaceChatPath } = await import("@/features/spaces/chat/chat_route");
  return {
    AgentAvatar: () => null,
    agentThreadEvent: "test:thread-list-shortcuts",
    useAgentAccountId: () => host.account,
    useSpaceAgents: () => [],
    usePersonalAgentsStore: (read: (s: { accountId: string }) => unknown) =>
      read({ accountId: host.account }),
    agentThreadPath: (space: string, channel: string, thread: string) =>
      spaceChatPath(space, new URLSearchParams({ conversation: channel, thread })),
  };
});
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const row = (id: string, extra: object = {}) => ({
  id,
  title: "Review " + id,
  space_id: "team",
  conversation_id: "agent:channel",
  last_activity_at: "2026-12-15T10:43:00Z",
  ...extra,
});
const list = {
  threads: [
    row("active"),
    row("first", { pinned_at: "2026-12-12" }),
    row("other", { space_id: "foreign" }),
    row("third", { settled_at: "2026-12-14" }),
  ],
};
const page = () => render(<WorkbenchThreadsPage spaceId="team" />);
const index = "/spaces/team/agent-threads";
const base = "/spaces/team/conversations/agent%3Achannel/agent-threads/";
const key = (target: HTMLElement, code: string, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(target, { key: code, code, metaKey: true, ...extra });
const focused = (element: HTMLElement) => {
  element.focus();
  return element;
};
const button = (name: string) =>
  screen.findByRole("button", { name: new RegExp("^Review " + name) });
const opened = () =>
  host.opened.mock.calls.map(([event]) =>
    new URL(event.detail.route, "https://example.org").searchParams.get("thread"),
  );
const unsubscribers: (() => void)[] = [];
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(host, {
    account: "alice",
    profile: "work",
    space: "team",
    generation: 1,
    transition: false,
    locked: false,
  });
  host.request.mockResolvedValue(list);
  window.addEventListener(openRouteEvent, host.opened);
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  window.removeEventListener(openRouteEvent, host.opened);
  for (const remove of unsubscribers.splice(0)) remove();
  vi.useRealTimers();
  cleanup();
});

it("jumps and traverses in filtered order without wrapping, opening a guessed tab, or starting a run", async () => {
  const tab = vi.fn();
  unsubscribers.push(
    registerShortcutHandler("workspace.tab_1", tab),
    registerShortcutHandler("workspace.next_tab", tab),
  );
  page();
  const first = await button("first");
  const search = focused(screen.getByLabelText("Search threads"));
  key(search, "Digit1");
  key(search, "Digit9");
  key(search, "Digit2", { repeat: true });
  key(search, "BracketLeft", { shiftKey: true, metaKey: false, ctrlKey: true });
  key(focused(first), "BracketLeft", { shiftKey: true, metaKey: false, ctrlKey: true });
  key(first, "BracketRight", { shiftKey: true, metaKey: false, ctrlKey: true });
  expect(opened()).toEqual(["first", "third", "active"]);
  fireEvent.change(search, { target: { value: "active" } });
  key(focused(search), "Digit1");
  expect(opened()).toEqual(["first", "third", "active", "active"]);
  expect(host.request).toHaveBeenCalledOnce();
  expect(tab).not.toHaveBeenCalled();
  key(search, "BracketRight", { shiftKey: true });
  expect(tab).toHaveBeenCalledOnce();
  key(document.body, "Digit1");
  expect(tab).toHaveBeenCalledTimes(2);
});
it("excludes folded rows, numbers only mounted results and hides jump hints at modifier release", async () => {
  host.request.mockResolvedValue({
    threads: [row("closed", { settled_at: "2026-12-14", group_name: "Launch" }), row("active")],
  });
  page();
  await button("active");
  expect(screen.getByRole("button", { name: /Launch/ }).getAttribute("aria-expanded")).toBe(
    "false",
  );
  expect(screen.queryByText("Review closed")).toBeNull();
  const search = focused(screen.getByLabelText("Search threads"));
  vi.useFakeTimers();
  key(search, "Meta");
  act(() => vi.advanceTimersByTime(199));
  expect(screen.queryByText("⌘1")).toBeNull();
  act(() => vi.advanceTimersByTime(1));
  expect(screen.getByText("⌘1")).toBeTruthy();
  expect(screen.queryByText("⌘2")).toBeNull();
  key(search, "Digit1");
  expect(opened()).toEqual(["active"]);
  fireEvent.keyUp(search, { key: "Meta" });
  expect(screen.queryByText("⌘1")).toBeNull();
});
it("keeps the original copy, pin and settle routes and leaves the command launcher available", async () => {
  const launcher = vi.fn();
  unsubscribers.push(registerShortcutHandler("workspace.show_commands", launcher));
  host.request.mockImplementation(async (url: string) =>
    url.startsWith(index)
      ? list
      : url.endsWith("/pinned")
        ? { pinned_at: "2026-12-14" }
        : { settled_at: "2026-12-14", snoozed_until: null, group_name: null },
  );
  page();
  const current = focused(await button("active"));
  key(current, "KeyC", { shiftKey: true });
  expect(host.copy).toHaveBeenCalledExactlyOnceWith(
    "misty://open/spaces/team/social/misty?conversation=agent%3Achannel&thread=active",
    "Thread link",
  );
  key(current, "KeyP", { shiftKey: true });
  expect(launcher).toHaveBeenCalledOnce();
  key(current, "KeyP", { shiftKey: true, altKey: true });
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(3));
  expect(host.request).toHaveBeenCalledWith(base + "active/pinned", { method: "PUT", body: "{}" });
  key(focused(await button("third")), "KeyS", { shiftKey: true });
  await waitFor(() =>
    expect(host.request).toHaveBeenCalledWith(base + "third/lifecycle", {
      method: "PATCH",
      body: JSON.stringify({ settled: false }),
    }),
  );
  expect(opened()).toEqual([]);
});
it("suppresses repeat, stale owner, hidden list, edit and busy row writes", async () => {
  host.locked = true;
  page();
  const row = focused(await button("active"));
  key(row, "KeyS", { shiftKey: true });
  key(row, "KeyP", { shiftKey: true, altKey: true });
  key(row, "KeyC", { shiftKey: true, repeat: true });
  key(row, "Digit1", { isComposing: true });
  row.dataset.tabKept = "";
  key(row, "Digit1");
  delete row.dataset.tabKept;
  const search = focused(screen.getByLabelText("Search threads"));
  key(search, "KeyC", { shiftKey: true });
  focused(row);
  host.transition = true;
  key(row, "Digit1");
  host.transition = false;
  host.generation++;
  key(row, "Digit1");
  key(row, "KeyC", { shiftKey: true });
  expect(host.copy).not.toHaveBeenCalled();
  expect(host.request).toHaveBeenCalledOnce();
  expect(opened()).toEqual([]);
});
