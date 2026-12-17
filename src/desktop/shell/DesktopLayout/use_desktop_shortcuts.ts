import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { useMistyPanelStore } from "@/features/agents";
import { openSignInSheet, openSignOutSheet } from "@/features/account";
import { useShortcutHandler } from "@/features/shortcuts";
import { requestRendererReload } from "./renderer_reload";
import { useWorkspaceFocusShortcuts } from "./use_workspace_focus_shortcuts";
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
    "misty.contextual_companion",
    useCallback(() => useMistyPanelStore.getState().toggle(), []),
  );
  useShortcutHandler(
    "navigation.refresh",
    useCallback(() => window.dispatchEvent(new Event("misty:refresh-focused-tool")), []),
  );
}
