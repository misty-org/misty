import { useRef } from "react";
import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import { agentTab, resetAgentTabs } from "@/features/agents/tabs/agent_tabs";
import { addPersonTab, openBlankBrowserTab } from "@/features/agents/tabs/agent_person_tabs";
import { privateScope } from "@/features/agents/tabs/private_profile";
import {
  resetAgentBrowser,
  showViewTab,
  updateBrowserTab,
  useAgentBrowser,
} from "./agent_browser_store";
import { closeBrowserPage, useReopenBrowserTab } from "./reopen_browser_tab";
import { useBrowserRecents } from "./use_browser_recents";
import { useBrowserCommands } from "./use_browser_commands";
import {
  currentGeneration,
  forgetClosedPages,
  recordClosedPage,
  takeClosedPage,
  useClosedPage,
} from "./closed_browser_pages";

const host = vi.hoisted(() => ({
  space: "design",
  account: "one",
  enabled: true,
  invoke: vi.fn(),
  fallback: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: host.invoke }));
vi.mock("@/features/shortcuts", async () => import("@/features/shortcuts/Runtime"));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => host.account,
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: "desk" }),
  currentWindowId: () => "window-1",
  spaceWindow: () => ({ spaceId: host.space }),
  setBrowserRuntimeKeepLive: vi.fn(),
  useProfileWindowStore: () => ({ profile: { id: "desk", name: "Desk" }, windowId: "window-1" }),
  useSpaceWindowStore: () => host.space,
}));
vi.mock("@/features/settings", () => {
  const getState = () => ({
    settings: { document: { general: { browser_session_history: host.enabled } } },
    shortcuts: { detectedPlatform: "macos", effectiveBindings: [], overrides: [] },
  });
  return {
    useSettingsStore: Object.assign((read: (s: unknown) => unknown) => read(getState()), {
      getState,
    }),
  };
});
vi.mock("@/features/browser", () => ({ shownPageBox: () => null }));
vi.mock("./agent_page_events", () => ({ followAgentPages: vi.fn() }));

const view = () => useAgentBrowser.getState().chats.room!.views[0]!;
const tab = () => useAgentBrowser.getState().tabs[view().shownScope]!;
const session = () => privateScope("room");
const visit = (path: string) => addPersonTab("room", view(), path);
const useReopen = () =>
  useReopenBrowserTab(
    "room",
    useAgentBrowser((s) => s.chats.room?.views[0]),
    session(),
    true,
  );
const close = (id: string) => closeBrowserPage(id, session());
const site = "https://docs.example.test/page";

function Surface() {
  const section = useRef<HTMLElement>(null);
  const field = useRef(null);
  const reopen = useReopen();
  const selected = useAgentBrowser((s) => s.tabs[view().shownScope]);
  useBrowserCommands({
    section,
    field,
    view: view(),
    session: session(),
    page: selected?.viewId ?? "",
    locked: false,
    reopen,
    add: vi.fn(),
    show: vi.fn(),
    navigate: vi.fn(),
  });
  return (
    <section ref={section} data-browser-shortcuts={selected?.viewId ?? ""}>
      <button>Address</button>
    </section>
  );
}

const dispatch = (e: KeyboardEvent) => dispatchShortcutEvent(e);
let stop: () => void;
beforeEach(() => {
  resetAgentTabs();
  resetAgentBrowser();
  host.account = "one";
  host.space = "design";
  host.enabled = true;
  host.fallback.mockReset();
  host.invoke.mockReset();
  openBlankBrowserTab("room");
  stop = registerShortcutHandler("workspace.reopen_tab", host.fallback);
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  stop();
  cleanup();
  resetAgentTabs();
  resetAgentBrowser();
});

it("restores only the latest eligible close once, from the existing active browser chord", async () => {
  const base = tab().scopeId;
  const a = visit(site + "/a"),
    b = visit(site + "/b");
  await close(a);
  await close(b);
  const old = agentTab(base)!;
  old.viewId = "agent-open";
  updateBrowserTab(base, { viewId: "agent-open" });
  render(<Surface />);
  const key = { metaKey: true, shiftKey: true, key: "T", code: "KeyT", cancelable: true };
  expect(dispatchShortcutEvent(new KeyboardEvent("keydown", key), false, "agent-stale")).toBe(
    false,
  );
  expect(view().tabs).toHaveLength(1);
  act(() => {
    dispatchShortcutEvent(new KeyboardEvent("keydown", key), false, "agent-open");
  });
  expect(tab().scopeId).not.toBe(b);
  expect(tab().url).toBe(site + "/b");
  expect(agentTab(tab().scopeId)).toMatchObject({
    byPerson: true,
    runId: "",
    taskId: "",
    viewId: "",
  });
  fireEvent.keyDown(screen.getByRole("button"), key);
  expect(tab().url).toBe(site + "/a");
  expect(view().tabs).toHaveLength(3);
  expect(host.fallback).not.toHaveBeenCalled();
  fireEvent.keyDown(document.body, key);
  expect(host.fallback).toHaveBeenCalledOnce();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("guards the original account, Space, live view, selected tab, settings, and pending replays", async () => {
  await close(visit(site));
  const { result } = renderHook(useReopen);
  const first = result.current!;
  host.account = "else";
  expect(first()).toBe(false);
  host.account = "one";
  host.space = "else";
  expect(first()).toBe(false);
  host.space = "design";
  host.enabled = false;
  expect(first()).toBe(false);
  host.enabled = true;
  const old = tab().scopeId;
  act(() => {
    visit("");
  });
  expect(first()).toBe(false);
  act(() => showViewTab("room", view().id, old));
  act(() => {
    expect(first()).toBe(true);
    expect(first()).toBe(false);
  });
  expect(tab().url).toBe(site);
  expect(result.current).toBeUndefined();
});

it("omits secrets, temporary profiles, pinned pages and worker sessions", async () => {
  for (const address of [
    "",
    "file:///tmp/no",
    "https://someone@invalid.test/",
    site + "?code=abc",
    site + "?auth=abc",
    site + "?session_id=abc",
    site + "#token=token",
  ])
    await close(visit(address));
  const scoped = addPersonTab("room", view(), site, {
    id: "profile",
    name: "Work",
    scope: session(),
  });
  await close(scoped);
  const pinned = visit(site);
  updateBrowserTab(pinned, { pinned: true });
  await close(pinned);
  const worker = visit(site);
  agentTab(worker)!.runId = "run";
  await close(worker);
  const other = visit(site);
  await closeBrowserPage(other, "different");
  host.enabled = false;
  await close(visit(site));
  host.enabled = true;
  expect(renderHook(useReopen).result.current).toBeUndefined();
});

it("forgets individual closed pages and invalidates in-flight closes on Clear history", async () => {
  await close(visit(site));
  const { result } = renderHook(() => ({
    recents: useBrowserRecents(
      "room",
      useAgentBrowser((s) => s.chats.room!.views[0]),
      true,
    ),
    restore: useReopen(),
  }));
  expect(result.current.restore).toBeTypeOf("function");
  act(() => result.current.recents.remove(site));
  expect(result.current.restore).toBeUndefined();
  await act(async () => {
    await close(visit(site));
  });
  expect(result.current.restore).toBeTypeOf("function");
  await act(async () => {
    const id = visit(site + "/next");
    const done = close(id);
    result.current.recents.clear();
    await done;
  });
  expect(result.current.restore).toBeUndefined();
});

it("keeps ten in-memory pages per conversation, drops oldest and blocks stale menu pops", () => {
  const owner = session();
  const record = (id: number) =>
    recordClosedPage(owner, { id: String(id), url: site + id }, currentGeneration());
  for (let i = 0; i < 11; i++) record(i);
  const { result } = renderHook(() => useClosedPage(owner));
  const stale = result.current!;
  act(() => record(11));
  expect(takeClosedPage(owner, stale)).toBeUndefined();
  for (let i = 11; i >= 2; i--)
    act(() => {
      expect(takeClosedPage(owner, result.current!)?.id).toBe(String(i));
    });
  expect(result.current).toBeUndefined();
  act(() => forgetClosedPages());
});

it("rejects a stale invocation after the browser pane closed and a forwarded chord in an empty pane", async () => {
  await close(visit(site));
  const { result, unmount } = renderHook(useReopen);
  const restore = result.current!;
  unmount();
  expect(restore()).toBe(false);
  expect(view().tabs).toHaveLength(1);
  forgetClosedPages();
  const base = tab().scopeId;
  agentTab(base)!.viewId = "agent-open";
  updateBrowserTab(base, { viewId: "agent-open" });
  render(<Surface />);
  const key = { metaKey: true, shiftKey: true, key: "T", code: "KeyT", cancelable: true };
  act(() => {
    dispatchShortcutEvent(new KeyboardEvent("keydown", key), false, "agent-open");
  });
  expect(view().tabs).toHaveLength(1);
  expect(host.fallback).not.toHaveBeenCalled();
});
