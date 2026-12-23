import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { usePreviewPage } from "./use_preview_page";
import type { Preview } from "./preview_history";

type Listener = (event: { payload: unknown }) => void;
const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  keep: vi.fn(),
  listen: vi.fn(),
  release: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/app-windows", () => ({ setBrowserRuntimeKeepLive: host.keep }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ listen: host.listen }),
}));
vi.mock("./workspace_sessions", () => ({ rememberSession: vi.fn() }));

const page: Preview = {
  owner: "owner",
  modeScope: "profile",
  terminalId: "mode-terminal-a",
  folder: "/bound",
  origin: "http://localhost:4321",
  id: "preview-a",
};
const publish = vi.fn();
function show() {
  return renderHook(({ request, active }) => usePreviewPage(request, publish, active), {
    initialProps: { request: page, active: true },
  });
}

beforeEach(() => {
  vi.resetAllMocks();
  host.listen.mockResolvedValue(host.release);
  host.invoke.mockResolvedValue(undefined);
});
afterEach(cleanup);

it("listens before creation, ignores stale reports and clears the matching load on stop", async () => {
  host.listen.mockImplementation(async (channel: string, handle: Listener) => {
    expect(channel).toBe("misty://preview-load");
    expect(host.invoke).not.toHaveBeenCalled();
    handle({ payload: { id: page.id, loading: true } });
    return host.release;
  });
  const { result, rerender, unmount } = show();
  await waitFor(() => expect(result.current.page).toBe(page.id));
  expect(result.current.loading).toBe(true);
  const notify: Listener = host.listen.mock.calls[0][1];
  act(() => {
    notify({ payload: { id: "another", loading: false } });
    notify({ payload: { id: page.id, loading: "false" } });
  });
  expect(result.current.loading).toBe(true);
  const stop = result.current.travel;
  await act(async () => stop("browser_webview_stop"));
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_stop", {
    request: { id: page.id },
  });
  expect(result.current.loading).toBe(false);
  rerender({ request: page, active: false });
  act(() => stop("browser_webview_stop"));
  expect(host.invoke).toHaveBeenCalledTimes(2);
  unmount();
  expect(host.release).toHaveBeenCalledOnce();
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_close", {
    request: { id: page.id },
  });
});

it("does not let a late stop clear the next load or act across a different owner", async () => {
  const { result, rerender } = show();
  await waitFor(() => expect(result.current.page).toBe(page.id));
  const notify: Listener = host.listen.mock.calls[0][1];
  const stop = result.current.travel;
  let finish!: () => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise<void>((done) => {
        finish = done;
      }),
  );
  act(() => {
    notify({ payload: { id: page.id, loading: true } });
    stop("browser_webview_stop");
    notify({ payload: { id: page.id, loading: false } });
    notify({ payload: { id: page.id, loading: true } });
  });
  await act(async () => finish());
  expect(result.current.loading).toBe(true);
  const next = { ...page, id: "preview-b", owner: "other" };
  rerender({ request: next, active: true });
  await waitFor(() => expect(result.current.page).toBe(next.id));
  const count = host.invoke.mock.calls.length;
  act(() => {
    notify({ payload: { id: page.id, loading: true } });
    stop("browser_webview_stop");
  });
  expect(result.current.loading).toBe(false);
  expect(host.invoke).toHaveBeenCalledTimes(count);
});

it("never opens the page when the owner leaves before the listener is ready", async () => {
  let resolve!: (unlisten: () => void) => void;
  host.listen.mockReturnValue(
    new Promise((done) => {
      resolve = done;
    }),
  );
  const { unmount } = show();
  await waitFor(() => expect(host.listen).toHaveBeenCalledOnce());
  unmount();
  await act(async () => resolve(host.release));
  expect(host.release).toHaveBeenCalledOnce();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("uses only the active private child for origin reload with no URL, page or folder data", async () => {
  const { result, rerender } = show();
  await waitFor(() => expect(result.current.page).toBe(page.id));
  const hard = result.current.hardReload;
  await act(async () => hard());
  expect(host.invoke).toHaveBeenLastCalledWith("browser_webview_reload", {
    request: { id: page.id, bypassCache: true },
  });
  rerender({ request: page, active: false });
  const count = host.invoke.mock.calls.length;
  act(() => hard());
  expect(host.invoke).toHaveBeenCalledTimes(count);
  const next = { ...page, id: "preview-b", owner: "other" };
  rerender({ request: next, active: true });
  await waitFor(() => expect(result.current.page).toBe(next.id));
  const after = host.invoke.mock.calls.length;
  act(() => hard());
  expect(host.invoke).toHaveBeenCalledTimes(after);
});
