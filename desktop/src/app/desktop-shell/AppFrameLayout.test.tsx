import "@app/setup/featureSeamsDesktop";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

vi.hoisted(() => vi.useFakeTimers({ toFake: ["setTimeout"] }));

const mocks = vi.hoisted(() => ({
  user: null as { id: string; email: string } | null,
  transitioning: false,
  nativeRecovery: false,
}));
vi.mock("@app/windows/recovery/workspaceRecoveryPlatform", async (original) => ({
  ...(await original<object>()),
  nativeWorkspaceRecoveryEnabled: () => mocks.nativeRecovery,
}));

vi.mock("@features/account", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  useAuth: () => ({
    user: mocks.user,
    transitioning: mocks.transitioning,
    accounts: mocks.user ? [{ id: mocks.user.id, email: mocks.user.email, name: "Test" }] : [],
  }),
}));

vi.mock("@features/spaces", async (importOriginal) => {
  const { create } = await import("zustand");
  return {
    ...(await importOriginal<Record<string, unknown>>()),
    useSpacesStore: create(() => ({ spaces: [{ id: "space-1" }], snapshotReady: true })),
  };
});

vi.mock("@app/desktop-shell/DesktopLayout", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  DesktopLayout: () => <div data-testid="desktop-layout">Desktop Layout Content</div>,
}));

vi.mock("@features/spaces/SpacesRealtimeBridge", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  SpacesRealtimeBridge: () => null,
}));

vi.mock("@features/account/updater/UpdateNotices", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  UpdateNotices: () => <div data-testid="update-notices" />,
  SignedOutUpdateCheck: () => null,
}));

import { AppFrameLayout } from "./AppFrameLayout";

beforeAll(async () => {
  await vi.advanceTimersByTimeAsync(2_000);
  vi.useRealTimers();
});
import { useWorkspaceRecoveryState } from "@app/windows/recovery/nativeWorkspaceRecovery";
import { useSetupStore } from "@features/account/setup/useSetupStore";

async function waitOutSplash() {
  const shown = () => document.querySelector('[data-testid="desktop-layout"]');
  for (let waited = 0; waited < 100 && !shown(); waited += 1)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
}

function LocationProbe() {
  const location = useLocation();
  return (
    <div data-testid="location-probe">
      {location.pathname}
      <span data-testid="location-state">{JSON.stringify(location.state)}</span>
    </div>
  );
}

describe("AppFrameLayout", () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeAll(async () => {
    await new Promise((resolve) => setTimeout(resolve, 2_100));
  }, 5_000);

  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    mocks.user = null;
    mocks.transitioning = false;
    mocks.nativeRecovery = false;
    useSetupStore.setState({ welcomed: true });
    useWorkspaceRecoveryState.setState({
      accountId: null,
      ready: false,
      usable: false,
      issue: null,
    });
    vi.clearAllMocks();
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    container.remove();
  });

  it("shows the welcome once, on first run, before the window", async () => {
    mocks.user = null;
    useSetupStore.setState({ welcomed: false });

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/"]}>
          <Routes>
            <Route path="/welcome" element={<LocationProbe />} />
            <Route element={<AppFrameLayout />}>
              <Route path="/" element={<div>Browser content</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    expect(container.querySelector('[data-testid="location-probe"]')?.textContent).toContain(
      "/welcome",
    );
    expect(container.querySelector('[data-testid="desktop-layout"]')).toBeNull();
  });

  it.each(["/build", "/new", "/spaces/one/files", "/spaces/one/home"])(
    "sends signed-out people from %s to sign in, to come back after",
    async (path) => {
      mocks.user = null;

      await act(async () => {
        root.render(
          <MemoryRouter initialEntries={[path]}>
            <Routes>
              <Route path="/signin" element={<LocationProbe />} />
              <Route element={<AppFrameLayout />}>
                <Route path="*" element={<div>App content</div>} />
              </Route>
            </Routes>
          </MemoryRouter>,
        );
      });

      expect(container.querySelector('[data-testid="location-probe"]')?.textContent).toContain(
        "/signin",
      );
      expect(container.querySelector('[data-testid="location-state"]')?.textContent).toBe(
        JSON.stringify({ from: path }),
      );
      expect(container.querySelector('[data-testid="desktop-layout"]')).toBeNull();
    },
  );

  it("sets up a first sign-in before the app opens", async () => {
    mocks.user = { id: "user-1", email: "user@example.com" };
    useSetupStore.setState({ welcomed: false });

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/spaces"]}>
          <Routes>
            <Route path="/setup" element={<LocationProbe />} />
            <Route element={<AppFrameLayout />}>
              <Route path="/spaces" element={<div>Spaces content</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    expect(container.querySelector('[data-testid="location-probe"]')?.textContent).toContain(
      "/setup",
    );
    expect(container.querySelector('[data-testid="location-state"]')?.textContent).toBe(
      JSON.stringify({ from: "/spaces" }),
    );
  });

  it("keeps the route and hook order stable while an account transition restores identity", async () => {
    mocks.transitioning = true;
    const view = () => (
      <MemoryRouter initialEntries={["/spaces"]}>
        <Routes>
          <Route path="/signin" element={<LocationProbe />} />
          <Route element={<AppFrameLayout />}>
            <Route path="/spaces" element={<div>Spaces content</div>} />
          </Route>
        </Routes>
      </MemoryRouter>
    );
    await act(async () => {
      root.render(view());
    });
    expect(container.querySelector('[data-testid="location-probe"]')).toBeNull();
    expect(container.querySelector('[data-testid="desktop-layout"]')).toBeNull();
    expect(container.textContent).toBe("");
    mocks.user = { id: "user-1", email: "user@example.com" };
    await act(async () => {
      root.render(view());
    });
    expect(container.querySelector('[data-testid="desktop-layout"]')).toBeNull();
    mocks.transitioning = false;
    await act(async () => {
      root.render(view());
    });
    await waitOutSplash();
    expect(container.querySelector('[data-testid="desktop-layout"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="location-probe"]')).toBeNull();
  });

  it("allows unauthenticated access to /signin without redirection and isolates auth route", async () => {
    mocks.user = null;

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/signin"]}>
          <Routes>
            <Route element={<AppFrameLayout />}>
              <Route path="/signin" element={<div>Sign In Screen</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    await waitOutSplash();
    expect(container.querySelector('[data-testid="desktop-layout"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="update-notices"]')).toBeNull();
  });

  it("allows unauthenticated access to /register without redirection and isolates auth route", async () => {
    mocks.user = null;

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/register"]}>
          <Routes>
            <Route element={<AppFrameLayout />}>
              <Route path="/register" element={<div>Register Screen</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    await waitOutSplash();
    expect(container.querySelector('[data-testid="desktop-layout"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="update-notices"]')).toBeNull();
  });

  it("sends a signed-out invite link to sign in, to come back to it", async () => {
    mocks.user = null;

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/invite/token-123"]}>
          <Routes>
            <Route path="/signin" element={<LocationProbe />} />
            <Route element={<AppFrameLayout />}>
              <Route path="/invite/:token" element={<div>Invite Preview</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    expect(container.querySelector('[data-testid="location-state"]')?.textContent).toBe(
      JSON.stringify({ from: "/invite/token-123" }),
    );
    expect(container.querySelector('[data-testid="desktop-layout"]')).toBeNull();
  });

  it("renders full app frame with services when user is authenticated", async () => {
    mocks.user = { id: "user-1", email: "user@example.com" };

    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/spaces"]}>
          <Routes>
            <Route element={<AppFrameLayout />}>
              <Route path="/spaces" element={<div>Spaces Page</div>} />
            </Route>
          </Routes>
        </MemoryRouter>,
      );
    });

    await waitOutSplash();
    expect(container.querySelector('[data-testid="desktop-layout"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="update-notices"]')).not.toBeNull();
  });

  it("resets the workspace only when the account changes", async () => {
    const errors = vi.spyOn(console, "error").mockImplementation(() => {});
    const view = () => (
      <MemoryRouter initialEntries={["/build"]}>
        <AppFrameLayout />
      </MemoryRouter>
    );
    mocks.user = { id: "account-a", email: "a@example.test" };
    await act(async () => root.render(view()));
    await waitOutSplash();
    const original = container.querySelector('[data-testid="desktop-layout"]');
    expect(original).not.toBeNull();
    await act(async () => root.render(view()));
    expect(container.querySelector('[data-testid="desktop-layout"]')).toBe(original);
    mocks.user = { id: "account-b", email: "b@example.test" };
    await act(async () => root.render(view()));
    await waitOutSplash();
    const switched = container.querySelector('[data-testid="desktop-layout"]');
    expect(switched).not.toBeNull();
    expect(switched).not.toBe(original);
    expect(container.querySelectorAll('[data-testid="desktop-layout"]')).toHaveLength(1);
    expect(errors.mock.calls.filter((args) => args.join(" ").includes("same key"))).toEqual([]);
  });

  it("keeps the signed-in browser mounted during local recovery failures", async () => {
    mocks.user = { id: "user-1", email: "user@example.com" };
    mocks.nativeRecovery = true;
    useWorkspaceRecoveryState.setState({
      accountId: "user-1",
      ready: false,
      usable: true,
      issue: "Keychain unavailable",
    });
    await act(async () => {
      root.render(
        <MemoryRouter initialEntries={["/build"]}>
          <AppFrameLayout />
        </MemoryRouter>,
      );
    });
    await waitOutSplash();
    expect(container.querySelector('[data-testid="desktop-layout"]')).not.toBeNull();
    expect(container.textContent).not.toContain("Local saving is unavailable");
    expect(container.textContent).not.toContain("Your workspace could not be restored");
    expect(container.querySelector('[role="dialog"]')).toBeNull();
  });
});
