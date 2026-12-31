import { describe, expect, it, vi } from "vitest";
import { routeForMistyDeepLink } from "@/routing/deepLinks";
import {
  beginGoogleSignInCodeWait,
  deliveredGoogleSignInCode,
  endGoogleSignInCodeWait,
} from "@/features/account/google/googleSignInCode";
import { isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute } from "@/routing/navigation";
import { useSignInSheetStore } from "@/features/account/sign-in-sheet/signInSheetStore";
import { takeSetupLink, useSetupLinkStore } from "@/features/account/setup/setupLinkStore";
import { useDeviceApprovalStore } from "@/features/account/devices/deviceApprovalStore";
import { openSettingsEvent, type OpenSettingsDetail } from "@/features/settings";
import { useDevicesDialog } from "@/shared/lib/devicesDialog";
import { openRouteEvent, type OpenRouteDetail } from "@/shared/lib/openRoute";

describe("Misty deep links", () => {
  it("opens Maintenance for legacy Storage links without performing maintenance", () => {
    const opened = vi.fn();
    window.addEventListener(openRouteEvent, opened);
    try {
      for (const target of ["storage?remove=1", "storage", "maintenance", "diagnostics"]) {
        routeForMistyDeepLink(
          "misty://settings/" + target,
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        );
      }
      expect(opened.mock.calls.map(([event]) => event.detail.route)).toEqual([
        "/hub?part=health&at=maintenance&row=Workspace+storage",
        "/hub?part=health&at=maintenance",
        "/hub?part=health&at=diagnostics",
      ]);
    } finally {
      window.removeEventListener(openRouteEvent, opened);
    }
  });

  it("opens what moved out of Settings where it is now, from links people kept", () => {
    const opened: (string | undefined)[] = [];
    const listen = (event: Event) =>
      opened.push((event as CustomEvent<OpenRouteDetail>).detail.route);
    window.addEventListener(openRouteEvent, listen);
    const devices: (string | undefined)[] = [];
    const stop = useDevicesDialog.subscribe(({ section }) => devices.push(section));
    try {
      for (const target of [
        "connections",
        "mobile-pairing",
        "engines-clis",
        "connected-apps",
        "server?x=1",
      ])
        expect(
          routeForMistyDeepLink(
            "misty://settings/" + target,
            isDeepLinkRouteAllowed,
            resolveAuthDeepLinkRoute,
          ),
        ).toBeNull();
      expect(opened).toEqual([
        "/hub?part=agents&at=engines-clis",
        "/hub?part=extensions&at=connected-apps",
      ]);
      expect(devices).toEqual(["connections", "mobile-pairing"]);
    } finally {
      stop();
      useDevicesDialog.getState().close();
      window.removeEventListener(openRouteEvent, listen);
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

  it("allows top-level Misty page deep links", () => {
    for (const page of [
      "/build",
      "/tasks",
      "/chats",
      "/library",
      "/bots",
      "/automations",
      "/calendar",
      "/hub",
    ]) {
      expect(isDeepLinkRouteAllowed(page)).toBe(true);
      expect(
        routeForMistyDeepLink(
          `misty://open${page}`,
          isDeepLinkRouteAllowed,
          resolveAuthDeepLinkRoute,
        ),
      ).toBe(page);
    }
  });

  it("never opens Files from a link outside Misty", () => {
    expect(isDeepLinkRouteAllowed("/files")).toBe(false);
    expect(isDeepLinkRouteAllowed("/files?path=/")).toBe(false);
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
