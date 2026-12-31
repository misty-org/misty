import { X } from "lucide-react";
import { IconButton } from "@misty-ui/desktop";

/**
 * The way back to the chat from a panel that covers it. Beside the chat it isn't drawn: the chat's
 * own bar has the button that opens and shuts the panel.
 */
export function CoveringPanelClose(props: { name: string; shortcut?: string; onClose(): void }) {
  return (
    <IconButton
      label={`Close ${props.name}`}
      shortcut={props.shortcut}
      onClick={props.onClose}
      className="hidden [[data-slot=framed-page-column][data-expanded]_&]:inline-flex"
    >
      <X />
    </IconButton>
  );
}
