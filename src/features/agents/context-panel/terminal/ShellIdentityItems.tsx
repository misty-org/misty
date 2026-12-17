import { MenuItem } from "@misty/ui";
import { Copy, Eraser, MessagesSquare, SquareTerminal } from "lucide-react";
import { useShortcutLabel } from "@/features/shortcuts";

export interface ShellIdentityActions {
  clearTitle?(): void;
  copySessionId?(): void;
  toggleNativeChat?(): void;
  showingChat?: boolean;
}

export function ShellIdentityItems({
  clearTitle,
  copySessionId,
  toggleNativeChat,
  showingChat,
}: ShellIdentityActions) {
  const clear = useShortcutLabel("terminal.clearPaneTitle");
  const copy = useShortcutLabel("terminal.copySessionId");
  const toggle = useShortcutLabel("terminal.toggleNativeChat");
  return (
    <>
      {clearTitle && (
        <MenuItem icon={Eraser} label="Clear pane title" shortcut={clear} onSelect={clearTitle} />
      )}
      {toggleNativeChat && (
        <MenuItem
          icon={showingChat ? SquareTerminal : MessagesSquare}
          label={showingChat ? "Show terminal" : "Show saved chat"}
          shortcut={toggle}
          onSelect={toggleNativeChat}
        />
      )}
      {copySessionId && (
        <MenuItem icon={Copy} label="Copy session ID" shortcut={copy} onSelect={copySessionId} />
      )}
    </>
  );
}
