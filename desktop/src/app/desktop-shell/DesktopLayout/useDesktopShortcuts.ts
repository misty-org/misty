import { useSidebarCollapsedStore } from "@app/shell/sidebarCollapsed";
import { openSignInSheet, openSignOutSheet } from "@features/account";
import { useShortcutHandler } from "@features/settings/shortcuts";
import { requestRendererReload } from "./startup/rendererReload";
import { useWorkspaceFocusShortcuts } from "./panes/useWorkspaceFocusShortcuts";
import { useCallback } from "react";

export function useDesktopShortcuts(options: {
  openSettingsOverlay: () => void;
  signedIn: boolean;
}) {
  const { openSettingsOverlay, signedIn } = options;
  useWorkspaceFocusShortcuts(signedIn);
  useShortcutHandler(
    "account.sign_in",
    useCallback(() => openSignInSheet("account"), []),
    !signedIn,
  );
  useShortcutHandler("account.sign_out", openSignOutSheet, signedIn);
  useShortcutHandler("workspace.toggle_sidebar", () =>
    useSidebarCollapsedStore.getState().toggle(),
  );
  useShortcutHandler("app.open_settings", openSettingsOverlay);
  useShortcutHandler(
    "app.forceReload",
    () => {
      void requestRendererReload();
    },
    signedIn,
  );
  useShortcutHandler(
    "navigation.refresh",
    useCallback(() => window.dispatchEvent(new Event("misty:refresh-focused-tool")), []),
  );
}
