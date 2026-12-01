import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  desktop: true,
  target: true,
  current: null as string[] | null,
  listener: null as ((urls: string[]) => void) | null,
  unlisten: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => host.desktop,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string) =>
    command === "profile_window_link_target" ? host.target : undefined,
  ),
}));
vi.mock("@tauri-apps/plugin-deep-link", () => ({
  getCurrent: vi.fn(async () => host.current),
  onOpenUrl: vi.fn(async (listener: (urls: string[]) => void) => {
    host.listener = listener;
    return host.unlisten;
  }),
}));

import { installMistyDeepLinkHandler } from "./deep_links";

const allowed = (route: string) => !route.startsWith("/forbidden");
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

let stop: (() => void) | undefined;

beforeEach(() => {
  host.desktop = true;
  host.target = true;
  host.current = null;
  host.listener = null;
  host.unlisten.mockClear();
});

afterEach(() => stop?.());

describe("opening Misty from a misty:// link", () => {
  it("opens the link Misty was launched with", async () => {
    host.current = ["misty://open/spaces/s1?from=mail"];
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await vi.waitFor(() => expect(navigate).toHaveBeenCalledWith("/spaces/s1?from=mail"));
  });

  it("opens a link that arrives while Misty runs, skipping web addresses", async () => {
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await vi.waitFor(() => expect(host.listener).not.toBeNull());
    host.listener!(["https://example.com", "misty://open/friends"]);
    await vi.waitFor(() => expect(navigate).toHaveBeenCalledWith("/friends"));
  });

  it("sends a sign-in link to the sign-in route", async () => {
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await vi.waitFor(() => expect(host.listener).not.toBeNull());
    host.listener!(["misty://auth"]);
    await vi.waitFor(() => expect(navigate).toHaveBeenCalledWith("/sign-in"));
  });

  it("goes nowhere for a route the app doesn't allow, or a link it ignores", async () => {
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await vi.waitFor(() => expect(host.listener).not.toBeNull());
    host.listener!(["misty://open/forbidden/place", "misty://trash"]);
    await settle();
    expect(navigate).not.toHaveBeenCalled();
  });

  it("leaves a link to the window the system picked for links", async () => {
    host.target = false;
    host.current = ["misty://open/friends"];
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await settle();
    await settle();
    expect(navigate).not.toHaveBeenCalled();
  });

  it("opens the same launch link once, even when the window is focused again", async () => {
    host.current = ["misty://open/friends"];
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await vi.waitFor(() => expect(navigate).toHaveBeenCalledTimes(1));
    window.dispatchEvent(new Event("focus"));
    await settle();
    await settle();
    expect(navigate).toHaveBeenCalledTimes(1);
  });

  it("stops listening once removed", async () => {
    stop = installMistyDeepLinkHandler(vi.fn(), allowed, () => "/sign-in");
    await vi.waitFor(() => expect(host.listener).not.toBeNull());
    stop();
    stop = undefined;
    expect(host.unlisten).toHaveBeenCalled();
  });

  it("does nothing outside the desktop app", async () => {
    host.desktop = false;
    const navigate = vi.fn();
    stop = installMistyDeepLinkHandler(navigate, allowed, () => "/sign-in");
    await settle();
    expect(host.listener).toBeNull();
  });
});
