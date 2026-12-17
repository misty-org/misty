import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { PrivateBrowserProfiles, canSelectProfile } from "./PrivateBrowserProfiles";
import {
  addBrowserTab,
  showViewTab,
  hydrateAgentBrowser,
  recoverableBrowser,
  resetAgentBrowser,
  useAgentBrowser,
} from "./agent_browser_store";
import {
  addPersonTab,
  navigateShownTab,
  openBlankBrowserTab,
} from "@/features/agents/tabs/agent_person_tabs";
import {
  agentTab,
  noteAgentPage,
  resetAgentTabs,
  switchPrivateProfile,
  wakeAgentTab,
} from "@/features/agents/tabs/agent_tabs";
import { useBrowserRecents } from "./use_browser_recents";
import { privateScope, privateProfiles } from "@/features/agents/tabs/private_profile";

const host = vi.hoisted(() => ({ space: "work", invoke: vi.fn(), close: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "alice",
  useAgentAccountId: () => "alice",
}));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: () => ({ profile: { id: "personal", name: "Personal" }, windowId: "one" }),
  useSpaceWindowStore: () => host.space,
  currentProfile: () => ({ id: "personal" }),
  currentWindowId: () => "one",
  spaceWindow: () => ({ spaceId: host.space }),
  setBrowserRuntimeKeepLive: vi.fn(),
  browserHomeUrl: () => "https://home.invalid",
}));
vi.mock("@/features/browser", () => ({ shownPageBox: () => null }));
vi.mock("@/features/shortcuts", () => ({ detectShortcutPlatform: () => "macos" }));
vi.mock("./agent_page_events", () => ({ followAgentPages: vi.fn() }));
vi.mock("@/features/settings", () => ({
  useSettingsStore: (read: (s: unknown) => unknown) => read({ settings: { document: {} } }),
}));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: vi.fn() }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: vi.fn() }));

const profile = { id: "bfdf8d04-85c4-4141-9920-0123456789ac", name: "QA" };
const blank = () => useAgentBrowser.getState().chats.room!.views[0]!;
const tab = () => useAgentBrowser.getState().tabs[blank().shownScope]!;
const path = "https://example.invalid/private?opaque=1";
const button = (name: string) => screen.getByRole("button", { name });
const open = () =>
  render(
    <TooltipProvider>
      <PrivateBrowserProfiles
        scope={privateScope("room")}
        conversation="room"
        view={blank()}
        page={tab()}
        onClose={host.close}
      />
    </TooltipProvider>,
  );
beforeEach(() => {
  resetAgentBrowser();
  resetAgentTabs();
  host.space = "work";
  host.close.mockReset();
  host.invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "browser_private_profiles" ? [profile] : undefined,
    );
  openBlankBrowserTab("room");
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
});
afterEach(() => {
  cleanup();
  resetAgentTabs();
  resetAgentBrowser();
});

it("opens a newly created temporary profile only after explicit confirmation and no URL replay", async () => {
  const id = blank().shownScope;
  const old = agentTab(id)!;
  old.viewId = "agent-before";
  old.url = path;
  const current = useAgentBrowser.getState();
  useAgentBrowser.setState({
    tabs: { [id]: { ...current.tabs[id]!, viewId: old.viewId, url: path } },
  });
  host.invoke.mockResolvedValueOnce([]);
  open();
  fireEvent.click(await screen.findByRole("button", { name: "New profile" }));
  fireEvent.change(screen.getByLabelText("Profile name"), { target: { value: " QA " } });
  fireEvent.click(button("Create profile"));
  await waitFor(() => expect(button("Close page and switch").hasAttribute("disabled")).toBe(false));
  expect(host.invoke).toHaveBeenCalledWith("browser_private_profiles", {
    scope: privateScope("room"),
    action: { kind: "create", name: "QA" },
  });
  expect(tab().url).toBe(path);
  fireEvent.click(button("Close page and switch"));
  await waitFor(() => expect(host.close).toHaveBeenCalled());
  expect(host.invoke).toHaveBeenCalledWith("browser_webview_close", {
    request: { id: "agent-before" },
  });
  expect(host.invoke).not.toHaveBeenCalledWith("browser_webview_create", expect.anything());
  expect(tab()).toMatchObject({
    privateProfile: { ...profile, scope: privateScope("room") },
    url: "",
    title: "",
    viewId: "",
  });
});

it("uses a fresh person-only webview, skips snapshots and never persists profile tabs", async () => {
  const initial = blank().shownScope;
  const binding = { ...profile, scope: privateScope("room") };
  const id = addPersonTab("room", blank(), "", binding);
  expect(await wakeAgentTab(id)).toBe(false);
  expect(await navigateShownTab(id, path)).toBe(true);
  const runtime = agentTab(id)!.viewId;
  expect(runtime).toMatch(/^agent-private-/);
  expect(host.invoke).toHaveBeenCalledWith("browser_webview_create", {
    request: expect.objectContaining({
      id: runtime,
      scopeId: id,
      url: path,
      privateProfile: { id: profile.id, scope: binding.scope },
    }),
  });
  noteAgentPage(runtime, { title: "Secret", loading: false });
  const raw = JSON.stringify(recoverableBrowser(useAgentBrowser.getState()));
  expect(raw).not.toMatch(/Secret|opaque|agent-private-|0123456789ac|QA/);
  const saved = hydrateAgentBrowser(raw);
  expect(saved.chats.room!.views[0]!.shownScope).toBe(initial);
  expect(hydrateAgentBrowser(JSON.stringify(useAgentBrowser.getState())).tabs[id]).toBeUndefined();
  expect(host.invoke.mock.calls.map((x) => x[0])).not.toContain("browser_webview_picture");
  expect(host.invoke.mock.calls.map((x) => x[0])).not.toContain("agent_workspace_bind_scope");
  host.space = "elsewhere";
  expect(await navigateShownTab(id, path)).toBe(false);
  expect(await wakeAgentTab(id)).toBe(false);
  expect(() => addPersonTab("room", blank(), path, binding)).toThrow("Profile changed");
});

it("rejects profile use in agent views, busy tabs, stale confirmations and active-session deletion", async () => {
  const scopeId = blank().shownScope;
  const binding = { ...profile, scope: privateScope("room") };
  expect(canSelectProfile({ ...blank(), taskId: "run" }, tab())).toBe(false);
  expect(canSelectProfile({ ...blank(), status: "working" }, tab())).toBe(false);
  expect(canSelectProfile(blank(), tab())).toBe(true);
  await expect(switchPrivateProfile(scopeId, binding, () => false)).rejects.toThrow();
  expect(agentTab(scopeId)?.privateProfile).toBeUndefined();
  await switchPrivateProfile(scopeId, binding, () => true);
  await expect(
    privateProfiles(binding.scope, { kind: "remove", id: binding.id }, () => true),
  ).rejects.toThrow();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("rejects an account or Space switch before assigning a returned profile", async () => {
  open();
  await screen.findByRole("button", { name: "New profile" });
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Tab profile" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));
  host.space = "other";
  fireEvent.click(button("Switch profile"));
  await screen.findByText(/Couldn’t switch/);
  expect(tab().privateProfile).toBeUndefined();
  expect(host.invoke).toHaveBeenCalledTimes(1);
});

it("omits private titles, addresses and top sites across tab changes", async () => {
  const base = blank().shownScope;
  const binding = { ...profile, scope: privateScope("room") };
  const id = addPersonTab("room", blank(), "", binding);
  await navigateShownTab(id, path);
  noteAgentPage(agentTab(id)!.viewId, { title: "Secret", loading: false });
  const { result } = renderHook(() =>
    useBrowserRecents(
      "room",
      useAgentBrowser((state) => state.chats.room!.views[0]),
      true,
    ),
  );
  expect(result.current.historyTools.enabled).toBe(false);
  expect(result.current.entries).toHaveLength(0);
  act(() => showViewTab("room", blank().id, base));
  expect(result.current.historyTools.enabled).toBe(true);
  expect(result.current.entries).toHaveLength(0);
  expect(result.current.sites).toHaveLength(0);
});
it("keeps the person's private view separate and reachable when workers need more views", async () => {
  resetAgentBrowser();
  resetAgentTabs();
  const worker = (id: string) =>
    addBrowserTab(
      "room",
      { id, label: id, taskId: id },
      { scopeId: id, title: "", viewId: "", url: "" },
    );
  worker("main");
  openBlankBrowserTab("room");
  const person = useAgentBrowser.getState().chats.room!.views[1]!;
  await switchPrivateProfile(
    person.shownScope,
    { ...profile, scope: privateScope("room") },
    () => true,
  );
  for (const id of ["one", "two", "three", "four"]) worker(id);
  const views = useAgentBrowser.getState().chats.room!.views;
  expect(views.map((v) => v.id)).toEqual(["main", person.id, "three", "four"]);
  expect(views[1]?.taskId).toBe("");
});
