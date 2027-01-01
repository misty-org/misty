import { StrictMode } from "react";
import { act, cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { normalizePreviewHistory } from "./previewHistory";
import { usePreviewTarget } from "@features/agents/work/previewTarget";
import { useWorkspacePreview } from "./WorkspacePreview";
import { dispatchShortcutEvent } from "@features/settings/shortcuts";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  sessions: vi.fn(),
  focused: true,
  presented: true,
  tauri: false,
  listeners: new Set<(event: { payload: unknown }) => void>(),
  focusOwner: vi.fn(),
  geometry: vi.fn(),
  keep: vi.fn(),
}));
vi.mock("@shared/platform/nativeInvoke", () => ({
  invoke: async () => {
    throw new Error("Offline");
  },
}));
vi.mock("@api/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@features/settings", () => ({
  openSettings: vi.fn(),
  useSettingsStore: Object.assign((read: (state: unknown) => unknown) => read({}), {
    getState: () => ({
      shortcuts: { effectiveBindings: [], overrides: [], detectedPlatform: "macos" },
    }),
  }),
}));
vi.mock("@features/settings/shortcuts", async () => import("@features/settings/shortcuts/Runtime"));
vi.mock("@shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (channel: string, handle: (event: { payload: unknown }) => void) => {
      if (channel === "misty://preview-load") return () => {};
      expect(channel).toBe("misty://preview-command");
      host.listeners.add(handle);
      return () => host.listeners.delete(handle);
    },
    setFocus: host.focusOwner,
  }),
}));
vi.mock("@app/windows", async () => ({
  ...(await import("@/tests/mocks/viewFocus")).viewFocusMock(() => host.focused),
  useBrowserRuntimeStore: () => host.presented,
  setBrowserRuntimeKeepLive: host.keep,
}));
vi.mock("@features/agents", () => ({
  readResourceSessions: host.sessions,
  localPageKey: (id: string) => "preview-page:" + id,
  useLocalPageGeometry: host.geometry,
}));
vi.mock("@features/browser", () => ({
  usePresentedPageHost: vi.fn(),
  BrowserNavigationButtons: ({ onReload }: { onReload: () => void }) => (
    <button onClick={onReload}>Reload</button>
  ),
}));

const scope = JSON.stringify(["alice", "personal", "one", "alpha"]);
const id = "mode-terminal-one";
const origin = "http://localhost:4321";
const target = () => usePreviewTarget.getState().target;
function Workspace({ root = "/one", owner = scope }: { root?: string; owner?: string }) {
  const preview = useWorkspacePreview(owner, "workspace", "tab", root);
  return preview.surface ?? <div>Workspace{preview.recovery}</div>;
}

beforeEach(() => {
  host.sessions.mockReset().mockResolvedValue([]);
  host.focused = true;
  host.tauri = false;
  host.presented = true;
  host.listeners.clear();
  host.focusOwner.mockReset().mockResolvedValue(undefined);
  host.invoke.mockReset().mockResolvedValue(undefined);
  host.geometry.mockClear();
  host.keep.mockClear();
});
afterEach(() => {
  cleanup();
  window.removeEventListener("keydown", handle, true);
});
const handle = (event: KeyboardEvent) => dispatchShortcutEvent(event);

it("creates one parked person-only view on explicit intent and closes it on owner change", async () => {
  const pane = render(
    <StrictMode>
      <Workspace />
    </StrictMode>,
  );
  expect(host.invoke).not.toHaveBeenCalled();
  const owner = target()!;
  act(() => owner.open(id, origin));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledOnce());
  const [command, args] = host.invoke.mock.calls[0];
  expect(command).toBe("browser_webview_create");
  expect(host.keep).toHaveBeenLastCalledWith(args.request.id, true);
  expect(args.request).toEqual({
    id: expect.stringMatching(/^preview-[0-9a-f-]+$/),
    url: "about:misty-local-preview",
    parked: true,
    x: 0,
    y: 0,
    width: 1,
    height: 1,
    localPreview: { modeScope: scope, terminalId: id, origin, folder: "/one" },
  });
  expect(host.geometry).toHaveBeenLastCalledWith(expect.anything(), args.request.id, {
    presentation: { zoom: 100, appearance: "system" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Reload" }));
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_reload", {
    request: { id: args.request.id },
  });
  pane.rerender(
    <StrictMode>
      <Workspace owner="other" />
    </StrictMode>,
  );
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", {
    request: { id: args.request.id },
  });
  expect(host.keep).toHaveBeenLastCalledWith(args.request.id, false);
  act(() => owner.open(id, origin));
  expect(screen.getByText("Workspace")).toBeTruthy();
  expect(host.invoke).toHaveBeenCalledTimes(3);
});

it("closes a late parked page without presenting it in a changed checkout", async () => {
  let complete!: () => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        complete = resolve;
      }),
  );
  const pane = render(<Workspace />);
  act(() => target()!.open(id, origin));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledOnce());
  pane.rerender(<Workspace root="/other" />);
  await act(async () => complete());
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", {
    request: { id: host.invoke.mock.calls[0][1].request.id },
  });
  expect(host.geometry.mock.calls.every(([, page]) => !page)).toBe(true);
});

it("keeps inactive and unlinked panes unavailable and shows failed launches without retry", async () => {
  host.focused = false;
  const pane = render(<Workspace />);
  expect(target()).toBeUndefined();
  host.focused = true;
  pane.rerender(<Workspace root="" />);
  expect(target()).toBeUndefined();
  pane.rerender(<Workspace />);
  host.invoke.mockRejectedValueOnce(new Error("gone"));
  act(() => target()!.open(id, origin));
  expect(await screen.findByText("This local preview is unavailable.")).toBeTruthy();
  expect(host.invoke).toHaveBeenCalledOnce();
});

it("keeps one native preview per selected port and hides inactive hosts without reloading", async () => {
  const pane = render(<Workspace />);
  const ports = target()!;
  act(() => ports.open(id, origin));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledOnce());
  const first = host.invoke.mock.calls[0][1].request.id;
  const second = "http://localhost:9876";
  act(() => ports.open(id, second));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
  const other = host.invoke.mock.calls[1][1].request.id;
  expect(first).not.toBe(other);
  const tab = screen.getByRole("tab", { name: origin });
  const another = screen.getByRole("tab", { name: second });
  expect(another.getAttribute("aria-selected")).toBe("true");
  fireEvent.click(tab);
  expect(tab.getAttribute("aria-selected")).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: "Reload" }));
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_reload", {
    request: { id: first },
  });
  act(() => ports.open(id, second));
  expect(another.getAttribute("aria-selected")).toBe("true");
  expect(host.invoke).toHaveBeenCalledTimes(3);
  fireEvent.click(screen.getByRole("button", { name: "Close " + second }));
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", { request: { id: other } });
  expect(screen.queryByRole("tab")).toBeNull();
  pane.unmount();
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", { request: { id: first } });
});

it("uses only paths on the verified terminal origin and never submits arbitrary URLs", async () => {
  render(<Workspace />);
  const ports = target()!;
  act(() => {
    ports.open("mode-terminal-scratch-not-eligible", origin);
    ports.open(id, "https://external.test");
    ports.open(id, "http://localhost:9876/other");
  });
  expect(host.invoke).not.toHaveBeenCalled();
  act(() => ports.open(id, origin));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledOnce());
  const field = screen.getByLabelText("Open path on this port");
  const enter = (value: string) => {
    fireEvent.change(field, { target: { value } });
    fireEvent.keyDown(field, { key: "Enter" });
  };
  for (const value of [
    "//localhost:1988/site",
    "/\\external.test",
    "https://external.test",
    "javascript:run()",
    "//user:pw@localhost:4321",
    "file:///outside",
  ])
    enter(value);
  expect(host.invoke).toHaveBeenCalledOnce();
  enter("/docs/start?tab=1#example");
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_navigate", {
    request: {
      id: host.invoke.mock.calls[0][1].request.id,
      url: origin + "/docs/start?tab=1#example",
    },
  });
});

it("retries an unavailable local page only on request with a new ID", async () => {
  host.invoke.mockRejectedValueOnce(new Error("gone"));
  render(<Workspace />);
  act(() => target()!.open(id, origin));
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
  const first = host.invoke.mock.calls[0][1].request;
  const second = host.invoke.mock.calls[1][1].request;
  expect(first.localPreview).toEqual(second.localPreview);
  expect(first.id).not.toBe(second.id);
});

it("routes only owned browser chords, including tab wrap, while leaving external targets alone", async () => {
  window.addEventListener("keydown", handle, true);
  render(<Workspace />);
  act(() => target()!.open(id, origin));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledOnce());
  const first = host.invoke.mock.calls[0][1].request.id;
  const field = () => screen.getByRole("combobox", { name: "Open path on this port" });
  const chord = (key: string, code: string, extra?: KeyboardEventInit) =>
    fireEvent.keyDown(field(), { key, code, metaKey: true, ...extra });
  fireEvent.keyDown(document.body, { key: "r", code: "KeyR", metaKey: true });
  chord("r", "KeyR", { isComposing: true });
  chord("r", "KeyR", { repeat: true });
  expect(host.invoke).toHaveBeenCalledOnce();
  chord("l", "KeyL");
  expect(document.activeElement).toBe(field());
  chord("r", "KeyR");
  chord("[", "BracketLeft");
  chord("]", "BracketRight");
  expect(host.invoke.mock.calls.slice(1).map(([cmd]) => cmd)).toEqual([
    "browser_webview_reload",
    "browser_webview_back",
    "browser_webview_forward",
  ]);
  chord("y", "KeyY");
  await screen.findByText("No recent paths");
  const other = "http://localhost:6222";
  act(() => target()!.open(id, other));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(5));
  const active = (name: string) => screen.getByRole("tab", { name }).getAttribute("aria-selected");
  expect(active(other)).toBe("true");
  expect(screen.queryByText("No recent paths")).toBeNull();
  chord("Tab", "Tab", { ctrlKey: true, metaKey: false });
  expect(active(origin)).toBe("true");
  chord("r", "KeyR");
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_reload", {
    request: { id: first },
  });
  chord("{", "BracketLeft", { shiftKey: true });
  expect(active(other)).toBe("true");
});

it("never accepts a general command from the native guest or replays it in a different owner", async () => {
  host.tauri = true;
  const pane = render(<Workspace />);
  act(() => target()!.open(id, origin));
  await waitFor(() => expect(host.listeners.size).toBe(1));
  const page = host.invoke.mock.calls[0][1].request.id;
  const [emit] = [...host.listeners];
  const send = (action: string, key = page) => emit({ payload: { id: key, action } });
  send("reload", "preview-non-owner");
  send("workspace.close_tab");
  send("app.switch_space");
  send("browser_webview_navigate");
  expect(
    dispatchShortcutEvent(
      new KeyboardEvent("keydown", { key: "r", code: "KeyR", metaKey: true }),
      false,
      page,
    ),
  ).toBe(false);
  expect(host.invoke).toHaveBeenCalledOnce();
  expect(host.focusOwner).not.toHaveBeenCalled();
  send("reload");
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_reload", { request: { id: page } });
  await act(async () => send("address"));
  expect(document.activeElement).toBe(screen.getByLabelText("Open path on this port"));
  host.presented = false;
  pane.rerender(<Workspace />);
  send("reload");
  host.presented = true;
  host.focused = false;
  pane.rerender(<Workspace />);
  send("forward");
  expect(host.invoke).toHaveBeenCalledTimes(2);
  pane.rerender(<Workspace root="/other" />);
  send("back");
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", { request: { id: page } });
  expect(host.listeners.size).toBe(0);
});

it("ignores a late native focus promise once a different preview tab is active", async () => {
  host.tauri = true;
  let finish!: () => void;
  host.focusOwner.mockImplementation(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
  );
  render(<Workspace />);
  act(() => target()!.open(id, origin));
  await waitFor(() => expect(host.listeners.size).toBe(1));
  const first = host.invoke.mock.calls[0][1].request.id;
  const [emit] = [...host.listeners];
  emit({ payload: { id: first, action: "history" } });
  act(() => target()!.open(id, "http://localhost:4521"));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
  await act(async () => finish());
  expect(screen.queryByText("No recent paths")).toBeNull();
  emit({ payload: { id: first, action: "reload" } });
  expect(host.invoke).toHaveBeenCalledTimes(2);
  const [current] = [...host.listeners];
  const next = host.invoke.mock.calls[1][1].request.id;
  host.focusOwner.mockResolvedValueOnce(undefined);
  await act(async () => current({ payload: { id: next, action: "nextTab" } }));
  expect(screen.getByRole("tab", { name: origin }).getAttribute("aria-selected")).toBe("true");
});

function Recoverable({
  root = "/approved",
  view = "owner",
  mode = scope,
  account = "alice",
}: {
  root?: string;
  view?: string;
  mode?: string;
  account?: string;
}) {
  const preview = useWorkspacePreview(mode, "workspace", view, root, undefined, {
    account,
    entries: [{ id: "workspace", name: "One", status: "in-progress", lastActivityAt: 1 }],
  });
  return preview.surface ?? <div>Workspace{preview.recovery}</div>;
}
const previewCache = () => localStorage.getItem("misty.device:shell.preview-tabs.v1") ?? "";

it("restores ordered active preview tabs without opening a page, persisting URLs or starting any terminals", async () => {
  const first = render(<Recoverable />);
  const other = "http://127.0.0.1:6345";
  act(() => target()!.open(id, origin));
  await screen.findByLabelText("Open path on this port");
  const input = screen.getByLabelText("Open path on this port");
  fireEvent.change(input, { target: { value: "/private/signin?token=forgotten#fragment" } });
  fireEvent.keyDown(input, { key: "Enter" });
  act(() => target()!.open(id, other));
  await waitFor(() => expect(previewCache()).toContain(other));
  const persisted = previewCache();
  for (const item of [
    "alice",
    "approved",
    "/private",
    "token",
    "fragment",
    id,
    "workspace",
    "preview-",
  ])
    expect(persisted).not.toContain(item);
  first.unmount();
  sessionStorage.clear();
  host.invoke.mockClear();
  const pane = render(<Recoverable />);
  const restore = await screen.findByRole("button", { name: /Restore 2 preview tabs/ });
  fireEvent.click(restore);
  const tabs = screen.getAllByRole("tab");
  expect(tabs[0].getAttribute("aria-label")).toBe(origin);
  expect(tabs[1].getAttribute("aria-selected")).toBe("true");
  fireEvent.click(tabs[0]);
  expect(screen.getByRole("button", { name: "Reconnect preview" })).toBeTruthy();
  expect(host.invoke).not.toHaveBeenCalled();
  expect(host.sessions).not.toHaveBeenCalled();
  // A different terminal now owns the same address.
  host.sessions.mockResolvedValueOnce([{ id: "mode-terminal-new", folder: "/approved" }]);
  fireEvent.click(screen.getByRole("button", { name: "Reconnect preview" }));
  await screen.findByRole("alert");
  expect(host.invoke).not.toHaveBeenCalled();
  host.sessions.mockResolvedValue([{ id, folder: "/approved" }]);
  host.invoke.mockResolvedValueOnce([{ terminalId: id, origin, localPreview: true }]);
  fireEvent.click(screen.getByRole("button", { name: "Reconnect preview" }));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
  expect(host.invoke.mock.calls[0]).toEqual([
    "project_terminal_ports",
    { modeScope: scope, device: false, terminalIds: [id] },
  ]);
  expect(host.invoke.mock.calls[1]).toMatchObject([
    "browser_webview_create",
    {
      request: {
        url: "about:misty-local-preview",
        parked: true,
        localPreview: { terminalId: id, origin, folder: "/approved", modeScope: scope },
      },
    },
  ]);
  pane.unmount();
});

it("keeps paused previews bound to one account, profile, Space, folder and view and forgets them on dismissal", async () => {
  const port = "http://[::1]:9380";
  const open = render(<Recoverable view="north" />);
  act(() => target()!.open(id, port));
  await waitFor(() => expect(previewCache()).toContain(port));
  open.unmount();
  host.invoke.mockClear();
  const restored = render(<Recoverable view="north" />);
  await screen.findByRole("button", { name: /Restore preview tab/ });
  for (const patch of [
    { view: "south" },
    { account: "bob" },
    { mode: JSON.stringify(["alice", "personal", "one", null]) },
    { mode: JSON.stringify(["alice", "work", "one", "alpha"]) },
    { root: "/other" },
  ]) {
    restored.rerender(<Recoverable view="north" {...patch} />);
    expect(screen.queryByRole("button", { name: /Restore preview tab/ })).toBeNull();
  }
  restored.rerender(<Recoverable view="north" />);
  fireEvent.click(await screen.findByRole("button", { name: "Dismiss saved previews" }));
  await waitFor(() => expect(previewCache()).not.toContain(port));
  expect(host.invoke).not.toHaveBeenCalled();
});

it("scrubs legacy metadata, invalid hosts and injected URL components when hydrating previews", () => {
  const terminalHash = "a".repeat(64);
  const pages = [
    "https://outside.test",
    "http://localhost:443",
    origin + "/path",
    origin + "?secret",
    origin + "#key",
    origin,
  ].map((origin) => ({ origin, terminalHash, loading: true, agent: "unsafe", path: "/password" }));
  expect(normalizePreviewHistory({ pages: [...pages, pages[5]], active: 2 })).toEqual({
    active: 0,
    pages: [{ origin, terminalHash }],
  });
  expect(normalizePreviewHistory({ pages: [{ origin, terminalHash: "invalid" }] })).toBeUndefined();
});

it("never persists a preview rejected before its native page exists", async () => {
  const port = "http://localhost:4217";
  const app = render(<Recoverable view="rejected" />);
  host.invoke.mockRejectedValueOnce(new Error("port closed"));
  act(() => target()!.open(id, port));
  await screen.findByText("This local preview is unavailable.");
  app.unmount();
  render(<Recoverable view="rejected" />);
  expect(previewCache()).not.toContain(port);
  expect(screen.queryByRole("button", { name: /Restore preview/ })).toBeNull();
});

it("runs Find on the live owner only, without including its origin, terminal or folder", async () => {
  host.tauri = true;
  render(<Workspace />);
  act(() => target()!.open(id, origin));
  await waitFor(() => expect(host.listeners.size).toBe(1));
  const page = host.invoke.mock.calls[0][1].request.id;
  const [emit] = [...host.listeners];
  await act(async () => emit({ payload: { id: page, action: "find" } }));
  const input = screen.getByLabelText("Find in page");
  fireEvent.change(input, { target: { value: "line" } });
  await act(async () => void fireEvent.keyDown(input, { key: "Enter" }));
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_find", {
    request: { id: page, operation: "start", query: "line" },
  });
});
