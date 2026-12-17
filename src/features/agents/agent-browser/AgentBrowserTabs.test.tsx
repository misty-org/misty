import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TabStrip } from "@misty/ui";
import { useBrowserPages, browserPageScope } from "./AgentBrowserTabs";
import {
  addBrowserTab,
  setBrowserExpanded,
  pinBrowserTab,
  updateBrowserTab,
  useAgentBrowser,
  resetAgentBrowser,
  browserTabActed,
} from "./agent_browser_store";

const host = vi.hoisted(() => ({
  space: "home",
  tabs: new Map<string, { viewId: string; busy: number; byPerson: boolean }>(),
  add: vi.fn(),
  close: vi.fn(),
  external: vi.fn(),
  confirm: vi.fn(),
  mute: vi.fn(),
  reveal: vi.fn(),
  empty: vi.fn(),
}));
vi.mock("@/features/agents/tabs/agent_person_tabs", () => ({ addPersonTab: host.add }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: (scope: string) => host.tabs.get(scope),
  closeAgentTab: host.close,
}));
vi.mock("@/features/shortcuts", () => ({ detectShortcutPlatform: () => "macos" }));
vi.mock("@/features/browser", () => {
  const state = { pages: { "browser:page-b": { media: { playing: true } } }, muted: {} };
  return {
    SiteIcon: () => null,
    pageMediaKey: ({ id }: { id: string }) => "browser:" + id,
    usePageMedia: Object.assign((f: (state: unknown) => unknown) => f(state), {
      getState: () => state,
    }),
    setPageMuted: host.mute,
  };
});
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: host.external }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: host.confirm }));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "alice" }));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: () => ({ profile: { id: "private" }, windowId: "one" }),
  useSpaceWindowStore: () => host.space,
}));

function Header() {
  const pages = useBrowserPages("chat", { reveal: host.reveal, onEmpty: host.empty })!;
  return (
    <TabStrip
      label="Browser panes"
      tabs={pages.tabs}
      active={pages.shown}
      onSelect={(id) => pages.show(browserPageScope(id)!)}
      onClose={(id) => void pages.close(browserPageScope(id)!)}
    />
  );
}
const add = (id: string, byPerson = true) => {
  host.tabs.set(id, { viewId: "page-" + id, busy: 0, byPerson });
  addBrowserTab(
    "chat",
    { id: "main", taskId: "one", label: "Main" },
    {
      scopeId: id,
      url: "https://example.test/" + id,
      title: "Page " + id,
      viewId: "page-" + id,
    },
    "done",
  );
};
const current = () => useAgentBrowser.getState().chats.chat!.views[0]!;
async function menu(id: string, name: string) {
  fireEvent.contextMenu(screen.getByRole("tab", { name: "Page " + id }));
  return screen.findByRole("menuitem", { name });
}
beforeEach(() => {
  vi.clearAllMocks();
  host.space = "home";
  host.tabs.clear();
  host.external.mockResolvedValue(undefined);
  resetAgentBrowser();
  add("a");
  add("b");
  add("agent", false);
  setBrowserExpanded("chat", true);
});
afterEach(cleanup);

it("pins a background page before unpinned pages without navigating and limits media actions to its native page", async () => {
  render(<Header />);
  fireEvent.click(await menu("b", "Pin tab"));
  expect(current().tabs).toEqual(["b", "a", "agent"]);
  expect(current().shownScope).toBe("agent");
  expect(screen.queryByRole("button", { name: "Close Page b" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Mute tab" }));
  expect(host.mute).toHaveBeenCalledWith({ kind: "browser", id: "page-b" }, true);
  host.tabs.get("b")!.viewId = "changed";
  fireEvent.click(screen.getByRole("button", { name: "Mute tab" }));
  expect(host.mute).toHaveBeenCalledOnce();
});

it("duplicates the selected URL as a new person tab in exactly the same browser view", async () => {
  render(<Header />);
  fireEvent.click(await menu("a", "Duplicate tab"));
  expect(host.add).toHaveBeenCalledWith(
    "chat",
    { id: "main", label: "Main", taskId: "one" },
    "https://example.test/a",
  );
  expect(host.reveal).toHaveBeenCalledOnce();
  expect(host.external).not.toHaveBeenCalled();
});

it("does not offer credentials or sign-in handoffs to duplicate or external navigation", async () => {
  updateBrowserTab("a", { url: "https://example.test/login?token=abc" });
  render(<Header />);
  const duplicate = await menu("a", "Duplicate tab");
  expect(duplicate.getAttribute("aria-disabled")).toBe("true");
  expect(screen.queryByRole("menuitem", { name: "Open in default browser" })).toBeNull();
  expect(host.add).not.toHaveBeenCalled();
});

it("closes only confirmed idle person pages, keeping pinned, busy and agent pages", async () => {
  add("pinned");
  add("busy");
  pinBrowserTab("chat", "main", "pinned", true);
  host.tabs.get("busy")!.busy = 1;
  host.confirm.mockResolvedValueOnce(true);
  render(<Header />);
  fireEvent.click(await menu("a", "Close others"));
  await waitFor(() => expect(host.close).toHaveBeenCalledExactlyOnceWith("b"));
  expect(host.empty).not.toHaveBeenCalled();
});

it("does not carry a close confirmation through a Space switch or task takeover", async () => {
  let resolve!: (confirmed: boolean) => void;
  host.confirm.mockImplementation(
    () =>
      new Promise<boolean>((ready) => {
        resolve = ready;
      }),
  );
  const page = render(<Header />);
  fireEvent.click(await menu("a", "Close others"));
  host.space = "changed";
  page.rerender(<Header />);
  await act(async () => resolve(true));
  expect(host.close).not.toHaveBeenCalled();
  fireEvent.click(await menu("a", "Close others"));
  act(() => browserTabActed("agent"));
  await act(async () => resolve(true));
  expect(host.close).not.toHaveBeenCalled();
  expect((await menu("a", "Duplicate tab")).getAttribute("aria-disabled")).toBe("true");
});
