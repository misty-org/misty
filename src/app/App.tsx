import { AppRouter } from "./Router";
import { NativeWindowSetup } from "./layouts/NativeWindowSetup";
import { NoticeViewport, TextCaret, TooltipProvider } from "@misty/ui";
import { McpProbeConfirmHost } from "@/features/engine-config/mcp";
import { ConfirmActionHost } from "./ConfirmActionHost";
import { ProjectPlaceHost } from "@/features/agents/projects/ProjectPlaceHost";
import { settingsBoolean, useSettingsStore } from "@/features/settings";

export function App() {
  const shortcutHints = useSettingsStore((state) =>
    settingsBoolean(state.settings?.document ?? {}, "shortcuts", "shortcut_hints_enabled", true),
  );
  return (
    <TooltipProvider shortcutHints={shortcutHints}>
      <NativeWindowSetup />
      <AppRouter />
      <McpProbeConfirmHost />
      <ConfirmActionHost />
      <ProjectPlaceHost />
      <NoticeViewport />
      <TextCaret />
    </TooltipProvider>
  );
}
