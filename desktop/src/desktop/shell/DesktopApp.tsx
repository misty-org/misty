import "@/styles/app.css";
import { RouterProvider } from "react-router-dom";
import { router } from "@/routing/RouteConfig";
import { UnsavedQuitGuard } from "@/features/app-windows";
import { NativeWindowSetup } from "./NativeWindowSetup";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";
import { ConfirmActionHost } from "@/setup/ConfirmActionHost";
import { settingsBoolean, useSettingsStore } from "@/features/settings";

export function App() {
  const shortcutHints = useSettingsStore((state) =>
    settingsBoolean(state.settings?.document ?? {}, "shortcuts", "shortcut_hints_enabled", true),
  );
  return (
    <TooltipProvider shortcutHints={shortcutHints}>
      <NativeWindowSetup />
      <UnsavedQuitGuard />
      <RouterProvider router={router} />
      <ConfirmActionHost />
      <NoticeViewport />
    </TooltipProvider>
  );
}
