import { useContext, useLayoutEffect } from "react";
import { PictureInPicture2 } from "lucide-react";
import { IconButton } from "@misty/ui";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { BottomBarModeContext } from "./bottom_bar_open_context";

/** Rendered only for an attached local shell or Herdr client. */
export function ContinueInWorkbench({ scope }: { scope: string }) {
  const navigation = useContext(BottomBarModeContext);
  const handoff = navigation?.terminalHandoff;
  const focused = useWorkspaceViewFocused();
  const active = focused && navigation?.mode === "terminal" && handoff?.scope === scope;
  useLayoutEffect(() => (active ? handoff.attach() : undefined), [active, handoff]);
  const resume = () => {
    if (!active) return false;
    handoff.carry();
    navigation.openSurface("workbench");
  };
  const shortcut = useShortcutLabel("workspace.floating_terminal");
  useShortcutHandler("workspace.floating_terminal", resume, active);
  if (!active) return null;
  return (
    <IconButton label="Continue in Workbench" shortcut={shortcut} onClick={resume}>
      <PictureInPicture2 />
    </IconButton>
  );
}
