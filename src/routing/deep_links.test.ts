import { describe, expect, it, vi } from "vitest";

import {
  linkedThreadFor,
  linkedThreadPath,
  linkedThreadLink,
} from "@/shared/lib/linked_thread_route";
import { routeForMistyDeepLink } from "@/routing/deep_links";
import {
  beginGoogleSignInCodeWait,
  deliveredGoogleSignInCode,
  endGoogleSignInCodeWait,
} from "@/features/account/google/google_sign_in_code";
import { isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute } from "@/routing/navigation";
import { useSignInSheetStore } from "@/features/account/sign-in-sheet/sign_in_sheet_store";
import { takeSetupLink, useSetupLinkStore } from "@/features/account/setup/setup_link_store";
import { useDeviceApprovalStore } from "@/features/account/devices/device_approval_store";
import { openSettingsEvent, type OpenSettingsDetail } from "@/features/settings";

describe("Misty deep links", () => {
  it("opens Maintenance for legacy Storage links without performing maintenance", () => {
    const opened = vi.fn();
    window.addEventListener(openSettingsEvent, opened);
    try {
      for (const target of [
        "storage?remove=1",
        "storage",
        "maintenance",
        "diagnostics",
        "projects",
        "connections",
        "access",
      ]) {
        routeForMistyDeepLink(
          "misty://settings/" + target,
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        );
      }
      expect(opened.mock.calls.map(([event]) => event.detail)).toEqual([
        { section: "maintenance", focus: "Workspace storage" },
        { section: "maintenance" },
        { section: "diagnostics" },
        { section: "projects" },
        { section: "connections" },
        { section: "access" },
      ]);
    } finally {
      window.removeEventListener(openSettingsEvent, opened);
    }
  });
  it("routes only a canonical account-bound linked thread, never an indirect connection", async () => {
    const target = await linkedThreadFor("alice", {
      spaceId: "Space1",
      channelId: "c:1",
      threadId: "Thread_A",
    });
    const url = linkedThreadLink(target);
    const resolve = (value: string) =>
      routeForMistyDeepLink(value, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
    expect(resolve(url)).toEqual(linkedThreadPath(target));
    expect(routeForMistyDeepLink(url, () => false, resolveAuthDeepLinkRoute)).toBeNull();
    for (const bad of [
      url + "&connect=true",
      url + "#host",
      url + "&owner=" + target.owner,
      url.replace("c:1", ".."),
      url.replace("c:1", "a%2Fb"),
      url.replace("Thread_A", "a/b"),
      url.replace("Space1", "../Space1"),
      url.replace("linked/", "user@linked/"),
      url.split("?")[0]!,
    ])
      expect(resolve(bad)).toBeNull();
  });
  it("opens agent review without accepting link-supplied authorization data", () => {
    const opened: (OpenSettingsDetail | undefined)[] = [];
    const listen = (event: Event) => opened.push((event as CustomEvent<OpenSettingsDetail>).detail);
    window.addEventListener(openSettingsEvent, listen);
    try {
      for (const suffix of ["?code=APPROVE", "#remote", "/space", "?server=other", ""]) {
        expect(
          routeForMistyDeepLink(
            "misty://connect-agent" + suffix,
            isDeepLinkRouteAllowed,
            resolveAuthDeepLinkRoute,
          ),
        ).toBeNull();
      }
      expect(opened).toEqual([{ section: "sessions", focus: "Connected agents" }]);
    } finally {
      window.removeEventListener(openSettingsEvent, listen);
    }
  });

  it("preserves query state for open-form Space links", () => {
    expect(
      routeForMistyDeepLink(
        "misty://open/spaces/space-one/assistant?source=notification",
        isDeepLinkRouteAllowed,
        resolveAuthDeepLinkRoute,
      ),
    ).toBe("/spaces/space-one/assistant?source=notification");
  });

  it("opens invitation redemption links inside the desktop app", () => {
    expect(
      routeForMistyDeepLink(
        "misty://open/invite/token-123",
        isDeepLinkRouteAllowed,
        resolveAuthDeepLinkRoute,
      ),
    ).toBe("/invite/token-123");
  });

  it("opens a settings page from a link, as the new sign-in email's does", () => {
    const opened: (OpenSettingsDetail | undefined)[] = [];
    const listen = (event: Event) => opened.push((event as CustomEvent<OpenSettingsDetail>).detail);
    window.addEventListener(openSettingsEvent, listen);
    try {
      expect(
        routeForMistyDeepLink(
          "misty://settings/sessions",
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        ),
      ).toBeNull();
      expect(opened).toEqual([{ section: "sessions", focus: undefined }]);
    } finally {
      window.removeEventListener(openSettingsEvent, listen);
    }
  });

  it("leaves the app where it is on a bare link, as model sign-ins open", () => {
    expect(
      routeForMistyDeepLink("misty://", isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute),
    ).toBeNull();
  });

  it("hands Google sign-in codes only to a sign-in that is waiting", () => {
    const route = (url: string) =>
      routeForMistyDeepLink(url, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
    expect(route("misty://auth/google/complete?code=ABCDEFGHJK")).toBeNull();
    expect(deliveredGoogleSignInCode()).toBe("");
    beginGoogleSignInCodeWait();
    expect(route("misty://auth/google/complete?code=abcde-0000")).toBeNull();
    expect(deliveredGoogleSignInCode()).toBe("");
    expect(route("misty://auth/google/complete?code=abcde-fghjk")).toBeNull();
    expect(deliveredGoogleSignInCode()).toBe("ABCDEFGHJK");
    endGoogleSignInCodeWait();
    expect(deliveredGoogleSignInCode()).toBe("");
  });

  it("opens the setup wizard filled in from a setup link", () => {
    const key = "misty_setup_abcdefghijklmnopqrstuvwxyz234567";
    const route = (url: string) =>
      routeForMistyDeepLink(url, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
    expect(route(`misty://setup?server=api.mistysys.com&key=${key}`)).toBeNull();
    expect(useSignInSheetStore.getState().reason).toBe("setup");
    expect(takeSetupLink()).toEqual({
      origin: "https://api.mistysys.com",
      apiBase: "https://api.mistysys.com/v1",
      setupKey: key,
    });
    useSignInSheetStore.getState().close();
    expect(route(`misty://setup?server=http://api.mistysys.com&key=${key}`)).toBeNull();
    expect(useSignInSheetStore.getState().reason).toBeNull();
    expect(useSetupLinkStore.getState().link).toBeNull();
  });

  it("opens the device approval from a device sign-in link", () => {
    expect(
      routeForMistyDeepLink(
        "misty://device?code=wdjb-mjht",
        isDeepLinkRouteAllowed,
        resolveAuthDeepLinkRoute,
      ),
    ).toBeNull();
    expect(useDeviceApprovalStore.getState()).toMatchObject({ open: true, code: "WDJB-MJHT" });
    useDeviceApprovalStore.setState({ open: false });
  });

  it("does not route retired device pairing links", () => {
    expect(
      routeForMistyDeepLink(
        "misty://devices/pair?session=pairing_abc&secret=SECRET",
        isDeepLinkRouteAllowed,
        resolveAuthDeepLinkRoute,
      ),
    ).toBeNull();
  });
  it("opens the pairing review only for an optional single Misty device code", () => {
    const visit = (link: string) =>
      routeForMistyDeepLink(link, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
    useDeviceApprovalStore.setState({ open: false, code: "" });
    expect(visit("misty://pair")).toBeNull();
    expect(useDeviceApprovalStore.getState()).toMatchObject({ open: true, code: "" });
    expect(visit("misty://open/pair?code=wdjbmjht")).toBeNull();
    expect(useDeviceApprovalStore.getState()).toMatchObject({ open: true, code: "WDJB-MJHT" });
    useDeviceApprovalStore.setState({ open: false, code: "" });
    const start = useDeviceApprovalStore.getState().request;
    for (const bad of [
      "?host=other",
      "?token=sample",
      "?code=BCDFGHJK&code=WDJBMJHT",
      "?code=BCDFGHJK&approve=true",
      "?code=BCDFGHJKx",
      "?code=BCDFGHJK#host",
      "/host",
    ])
      expect(visit("misty://pair" + bad)).toBeNull();
    expect(useDeviceApprovalStore.getState()).toMatchObject({
      open: false,
      code: "",
      request: start,
    });
  });
});

it("accepts only opaque local draft IDs and rejects prompt-bearing variants", () => {
  const open = (link: string) =>
    routeForMistyDeepLink(link, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
  const id = "438626b0-eb1a-4a11-85d6-fd6a2d8d7212";
  const link = "misty://open/draft/" + id;
  expect(open(link)).toBe("/draft/" + id);
  expect(open("misty://draft/" + id)).toBe("/draft/" + id);
  for (const invalid of [
    link + "?text=unsafe",
    link + "#token",
    link + "/extra",
    "misty://open/draft",
    "misty://draft/not-a-uuid",
    "misty://open/draft/%2Fagents",
  ])
    expect(open(invalid)).toBeNull();
});

describe("Personal Library share routes", () => {
  const id = "f12e6d5b-b2be-45ab-ad27-8b61f0d41184";
  const route = "/home/library?share=" + id;
  const link = "misty://open" + route;
  const resolve = (value: string) =>
    routeForMistyDeepLink(value, isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute);
  it("accepts a canonical opaque grant id only on the personal library route", () => {
    expect(resolve(link)).toBe(route);
    expect(routeForMistyDeepLink(link, () => false, resolveAuthDeepLinkRoute)).toBeNull();
    for (const bad of [
      "misty://open/home/library",
      "misty://open/home/library?share=bad",
      "misty://open/home/agents?share=" + id,
      link.replace("open/", "user@open/"),
      link.replace("open/", "open:9000/"),
      link.replace("/home", "/x/../home"),
      link.replace("open/home", "home"),
      link.replace("misty://", "https://"),
      link + "#token",
      link + "&share=" + id,
      link + "&version=4",
      link + "&download=1",
      link + "&username=ana",
      link + "&server=https://example.com",
      link + "/../",
    ])
      expect(resolve(bad), bad).toBeNull();
  });
});

describe("OAuth broker callback deep links", () => {
  it("dispatches misty:oauth-callback without navigating and ignores hash-bearing links", () => {
    const received: unknown[] = [];
    const listener = (event: Event) => received.push((event as CustomEvent).detail);
    window.addEventListener("misty:oauth-callback", listener);
    try {
      expect(
        routeForMistyDeepLink(
          "misty://oauth/callback?code=abc123&state=st-1",
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        ),
      ).toBeNull();
      expect(received).toEqual([
        {
          url: "misty://oauth/callback?code=abc123&state=st-1",
          code: "abc123",
          state: "st-1",
          error: "",
        },
      ]);

      received.length = 0;
      expect(
        routeForMistyDeepLink(
          "misty://oauth/callback?code=abc123&state=st-1#frag",
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        ),
      ).toBeNull();
      expect(received).toHaveLength(0);
    } finally {
      window.removeEventListener("misty:oauth-callback", listener);
    }
  });
});
