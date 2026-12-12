import { describe, expect, it } from "vitest";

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
});
