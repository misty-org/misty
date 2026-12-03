import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SpacesRealtimeBridge } from "./SpacesRealtimeBridge";

const mocks = vi.hoisted(() => ({
  auth: { user: { id: "user-1" } as { id: string } | null, transitioning: false },
  spaces: {
    loading: false,
    snapshotReady: true,
    error: null as string | null,
    load: vi.fn(async () => undefined),
    connectRealtime: vi.fn(async () => undefined),
    disconnectRealtime: vi.fn(),
    clearError: vi.fn(),
  },
  report: vi.fn(),
}));

vi.mock("@/features/account", () => ({ useAuth: () => mocks.auth }));
vi.mock("@/shared/platform/system_errors", () => ({ reportSystemError: mocks.report }));
vi.mock("./list/space_claims_tool", () => ({ registerSpaceClaimsTool: () => () => {} }));
vi.mock("./list/SpaceAgentsBroadcast", () => ({
  SpaceAgentsBroadcast: () => <i data-testid="agents" />,
}));
vi.mock("./list/use_spaces_store", () => ({
  useSpacesStore: Object.assign(
    (selector: (state: typeof mocks.spaces) => unknown) => selector(mocks.spaces),
    { getState: () => mocks.spaces },
  ),
}));

describe("SpacesRealtimeBridge errors", () => {
  let container: HTMLDivElement;
  let root: Root;

  const render = () => act(async () => root.render(<SpacesRealtimeBridge />));

  beforeEach(() => {
    vi.useFakeTimers();
    mocks.auth.user = { id: "user-1" };
    mocks.auth.transitioning = false;
    mocks.spaces.loading = false;
    mocks.spaces.snapshotReady = true;
    mocks.spaces.error = null;
    Object.values(mocks.spaces).forEach(
      (value) => typeof value === "function" && value.mockClear(),
    );
    mocks.report.mockClear();
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    vi.useRealTimers();
    container.remove();
  });

  it("reports a lasting Spaces error once", async () => {
    mocks.spaces.error = "The server refused";
    await render();
    expect(mocks.report).not.toHaveBeenCalled();
    await act(async () => vi.advanceTimersByTimeAsync(1_300));
    expect(mocks.report).toHaveBeenCalledWith({
      error: "The server refused",
      scope: "spaces:realtime",
      intent: "background",
      title: "Spaces needs attention",
    });
    await render();
    await act(async () => vi.advanceTimersByTimeAsync(1_300));
    expect(mocks.report).toHaveBeenCalledTimes(1);
  });

  it("doesn't report an error that cleared before it was shown", async () => {
    mocks.spaces.error = "Brief";
    await render();
    mocks.spaces.error = null;
    await act(async () => vi.advanceTimersByTimeAsync(1_300));
    expect(mocks.report).not.toHaveBeenCalled();
  });

  it("doesn't report while Spaces are still loading", async () => {
    mocks.spaces.error = "Busy";
    mocks.spaces.loading = true;
    await render();
    await act(async () => vi.advanceTimersByTimeAsync(1_300));
    expect(mocks.report).not.toHaveBeenCalled();
  });

  it("keeps a reconnect error while the list has never loaded", async () => {
    mocks.spaces.error = "Failed to fetch";
    mocks.spaces.snapshotReady = false;
    await render();
    expect(mocks.spaces.clearError).not.toHaveBeenCalled();
    expect(mocks.report).not.toHaveBeenCalled();
  });

  it("disconnects once signed out, and shows nothing", async () => {
    await render();
    expect(container.querySelector("[data-testid=agents]")).not.toBeNull();
    mocks.auth.user = null;
    await render();
    await act(async () => vi.advanceTimersByTimeAsync(1));
    expect(mocks.spaces.disconnectRealtime).toHaveBeenCalled();
    expect(container.querySelector("[data-testid=agents]")).toBeNull();
  });

  it("disconnects after it goes away", async () => {
    await render();
    await act(async () => root.unmount());
    root = createRoot(container);
    await act(async () => vi.advanceTimersByTimeAsync(1));
    expect(mocks.spaces.disconnectRealtime).toHaveBeenCalledTimes(1);
  });
});
