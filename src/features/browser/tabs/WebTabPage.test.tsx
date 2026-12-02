import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { create } from "zustand";
import type * as UiModule from "@misty/ui";

const invoke = vi.hoisted(() => vi.fn());
const notify = vi.hoisted(() => vi.fn());
const title = vi.hoisted(() => vi.fn());
const runtime = vi.hoisted(() => ({ store: null as unknown }));
const tabs = vi.hoisted(() => ({
  findInPage: vi.fn(),
  goBack: vi.fn(),
  goForward: vi.fn(),
  goTo: vi.fn(),
  reload: vi.fn(),
  setZoom: vi.fn(),
  stopLoading: vi.fn(),
  wakeWebTab: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => new Promise(() => undefined)) }));
vi.mock("@misty/ui", async (importOriginal) => ({
  ...(await importOriginal<typeof UiModule>()),
  notify,
}));
vi.mock("@/features/app-windows", () => ({
  get useBrowserRuntimeStore() {
    return runtime.store;
  },
  useWorkspaceViewTitle: title,
}));
vi.mock("./web_tabs", () => tabs);
vi.mock("./use_web_page_geometry", () => ({
  useWebPageGeometry: () => undefined,
  webPageKey: (viewId: string) => `web-page:${viewId}`,
}));

import { WebTabPage } from "./WebTabPage";
import { addPermissionAsk, useWebPermissionAsks } from "./web_permissions";
import { ensureWebTab, updateWebTab, useWebTabs } from "./web_tab_store";

runtime.store = create<{ presented: Record<string, boolean> }>(() => ({ presented: {} }));

const tabId = "web-page0000";

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  useWebTabs.setState({ tabs: {} });
  useWebPermissionAsks.setState({ asks: [] });
  notify.mockReset();
  title.mockReset();
  for (const fn of Object.values(tabs)) fn.mockReset();
  tabs.findInPage.mockResolvedValue({ current: 1, total: 3 });
  tabs.wakeWebTab.mockResolvedValue(true);
  tabs.goTo.mockResolvedValue(undefined);
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_downloads_list") return [];
    if (command === "browser_history_recent") return [];
    if (command === "browser_history_list") return [];
    if (command === "browser_history_suggest") return [];
    return undefined;
  });
});

afterEach(cleanup);

function page(extra: Partial<Parameters<typeof WebTabPage>[0]> = {}) {
  const props = {
    tabId,
    viewId: "view-1",
    spaceId: "space-1",
    spaceName: (id: string) => id,
    onShowFiles: vi.fn(),
    onSwitchTab: vi.fn(),
    onOpenBeside: vi.fn(),
    ...extra,
  };
  render(<WebTabPage {...props} />);
  return props;
}

function liveTab(change: Parameters<typeof updateWebTab>[1] = {}) {
  ensureWebTab(tabId, "https://example.com/");
  updateWebTab(tabId, { viewId: "page-1", title: "Example", ...change });
}

const openMenu = () =>
  fireEvent.keyDown(screen.getByRole("button", { name: "More" }), { key: "Enter" });

it("opens a new tab on Google and names it after its page", async () => {
  page();
  await waitFor(() =>
    expect(tabs.wakeWebTab).toHaveBeenCalledWith(tabId, "space-1", expect.any(HTMLElement)),
  );
  expect(title).toHaveBeenLastCalledWith("view-1", "google.com");
  act(() => updateWebTab(tabId, { title: "Google" }));
  expect(title).toHaveBeenLastCalledWith("view-1", "Google");
});

it("says the page couldn't open and tries again", async () => {
  tabs.wakeWebTab.mockResolvedValueOnce(false);
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await waitFor(() => expect(tabs.wakeWebTab).toHaveBeenCalledTimes(2));
});

it("says a page failed to load, and offline in plain words", () => {
  liveTab({ failure: { url: "https://down.example/", offline: false, message: "Server error" } });
  page();
  expect(screen.getByText("This page couldn't open")).toBeTruthy();
  expect(screen.getByText("Server error")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(tabs.reload).toHaveBeenCalledWith(tabId);
  act(() =>
    updateWebTab(tabId, { failure: { url: "https://down.example/", offline: true, message: "" } }),
  );
  expect(screen.getByText("You're offline")).toBeTruthy();
});

it("travels, reloads and stops from its bar", () => {
  liveTab({ canGoBack: true, canGoForward: true });
  page();
  expect(tabs.wakeWebTab).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  fireEvent.click(screen.getByRole("button", { name: "Forward" }));
  fireEvent.click(screen.getByRole("button", { name: "Reload" }));
  expect(tabs.goBack).toHaveBeenCalledWith(tabId);
  expect(tabs.goForward).toHaveBeenCalledWith(tabId);
  expect(tabs.reload).toHaveBeenCalledWith(tabId);
  act(() => updateWebTab(tabId, { loading: true }));
  fireEvent.click(screen.getByRole("button", { name: "Stop loading" }));
  expect(tabs.stopLoading).toHaveBeenCalledWith(tabId);
});

it("goes where the address field says", () => {
  liveTab();
  page();
  const field = screen.getByRole("textbox", { name: "Address" });
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: "pizza" } });
  fireEvent.keyDown(field, { key: "Enter" });
  expect(tabs.goTo).toHaveBeenCalledWith(tabId, "pizza", "space-1");
});

it("finds text on the page and steps through it", async () => {
  liveTab();
  page();
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Find on page" }));
  const bar = await screen.findByRole("search", { name: "Find on page" });
  await waitFor(() => expect(tabs.findInPage).toHaveBeenCalledWith(tabId, "", "clear", false));
  const input = within(bar).getByRole("textbox");
  fireEvent.change(input, { target: { value: "pizza" } });
  await waitFor(() => expect(tabs.findInPage).toHaveBeenCalledWith(tabId, "pizza", "next", false));
  expect(await within(bar).findByText("1/3")).toBeTruthy();
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  expect(tabs.findInPage).toHaveBeenLastCalledWith(tabId, "pizza", "previous", false);
  fireEvent.keyDown(input, { key: "Enter" });
  expect(tabs.findInPage).toHaveBeenLastCalledWith(tabId, "pizza", "next", false);
  fireEvent.keyDown(input, { key: "Escape" });
  expect(tabs.findInPage).toHaveBeenLastCalledWith(tabId, "", "clear", false);
  expect(screen.queryByRole("search", { name: "Find on page" })).toBeNull();
});

it("zooms, prints and inspects the page, saying when that fails", async () => {
  liveTab();
  page();
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Print" }));
  expect(invoke).toHaveBeenCalledWith("browser_webview_print", { request: { id: "page-1" } });
  invoke.mockImplementation(async (command: string) => {
    if (command === "browser_webview_inspect") throw new Error("Inspector is off");
    return [];
  });
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Web Inspector" }));
  await waitFor(() =>
    expect(notify).toHaveBeenCalledWith({ message: "Inspector is off", tone: "error" }),
  );
  openMenu();
  fireEvent.keyDown(screen.getByRole("menuitem", { name: "Zoom 100%" }), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "200%" }));
  expect(tabs.setZoom).toHaveBeenCalledWith(tabId, 2);
});

it("saves the page into the Space's files and offers to show it", async () => {
  liveTab({ spaceId: "space-2" });
  invoke.mockImplementation(async (command: string) =>
    command === "browser_webview_save_page" ? { fileName: "Example.html" } : [],
  );
  const props = page();
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Save page" }));
  expect(invoke).toHaveBeenCalledWith("browser_webview_save_page", {
    request: { id: "page-1", title: "Example", spaceId: "space-2" },
  });
  await waitFor(() => expect(notify).toHaveBeenCalled());
  const notice = notify.mock.calls[0]![0];
  expect(notice.message).toBe("Saved Example.html");
  notice.action.onSelect();
  expect(props.onShowFiles).toHaveBeenCalledWith("space-2");
});

it("says when saving fails", async () => {
  liveTab();
  invoke.mockImplementation(async (command: string) => {
    if (command === "browser_webview_save_page") throw "Disk full";
    return [];
  });
  page();
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Save page" }));
  await waitFor(() => expect(notify).toHaveBeenCalledWith({ message: "Disk full", tone: "error" }));
});

it("plays a video in picture in picture, or says why not", async () => {
  liveTab();
  const results = ["none", "unsupported", "started"];
  invoke.mockImplementation(async (command: string) =>
    command === "browser_webview_picture_in_picture" ? { result: results.shift() } : [],
  );
  page();
  for (let index = 0; index < 3; index += 1) {
    openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Picture in picture" }));
  }
  await waitFor(() => expect(notify).toHaveBeenCalledTimes(2));
  expect(notify).toHaveBeenCalledWith({ message: "There's no video on this page." });
  expect(notify).toHaveBeenCalledWith({
    message: "This video can't play in picture in picture.",
    tone: "error",
  });
  invoke.mockRejectedValue(new Error("no"));
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Picture in picture" }));
  await waitFor(() =>
    expect(notify).toHaveBeenLastCalledWith({
      message: "Picture in picture didn't start.",
      tone: "error",
    }),
  );
});

it("translates the page beside it", async () => {
  liveTab();
  const translator = {
    translate: vi.fn(async () => "Translated text"),
    render: (text: string) => <p>{text}</p>,
  };
  invoke.mockImplementation(async (command: string) =>
    command === "browser_webview_page_text" ? { title: "", lang: "fr", text: "Bonjour" } : [],
  );
  page({ translator });
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Translate page" }));
  expect(await screen.findByText("Translated text")).toBeTruthy();
});

it("shows all history and goes to a page from it", async () => {
  liveTab();
  invoke.mockImplementation(async (command: string) =>
    command === "browser_history_list"
      ? [{ url: "https://visited.example/", title: "Visited", lastVisit: Date.now() }]
      : [],
  );
  page();
  openMenu();
  fireEvent.keyDown(screen.getByRole("menuitem", { name: "History" }), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Show all history" }));
  fireEvent.click(await screen.findByText("Visited"));
  expect(tabs.goTo).toHaveBeenCalledWith(tabId, "https://visited.example/", "space-1");
  await waitFor(() => expect(screen.queryByText("Visited")).toBeNull());
});

it("asks the page's permission and refuses it once the page goes", () => {
  liveTab();
  page();
  act(() =>
    addPermissionAsk({
      id: "ask-1",
      page: "page-1",
      origin: "https://example.com",
      kinds: ["location"],
    }),
  );
  expect(screen.getByText("example.com wants to know your location")).toBeTruthy();
  cleanup();
  expect(invoke).toHaveBeenCalledWith("browser_site_permission_answer", {
    request: { id: "ask-1", allow: false, remember: false },
  });
});

it("takes a picture of the page to mark up, and Cancel goes back to the page", async () => {
  Object.defineProperty(HTMLImageElement.prototype, "decode", {
    configurable: true,
    value: () => Promise.resolve(),
  });
  liveTab();
  invoke.mockImplementation(async (command: string) =>
    command === "browser_webview_picture" ? { dataUrl: "data:image/png;base64,AAAA" } : [],
  );
  const onAddToChat = vi.fn(async () => undefined);
  page({ onAddToChat });
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Annotate page" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("browser_webview_picture", {
      request: { id: "page-1", width: 1280 },
    }),
  );
  expect(await screen.findByRole("button", { name: "Pen" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(screen.getByRole("textbox", { name: "Address" })).toBeTruthy();
});

it("says when the page's picture can't be taken", async () => {
  liveTab();
  invoke.mockImplementation(async (command: string) =>
    command === "browser_webview_picture" ? {} : [],
  );
  page({ onAddToChat: vi.fn() });
  openMenu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Annotate page" }));
  await waitFor(() =>
    expect(notify).toHaveBeenCalledWith({
      message: "The page's picture couldn't be taken.",
      tone: "error",
    }),
  );
});
