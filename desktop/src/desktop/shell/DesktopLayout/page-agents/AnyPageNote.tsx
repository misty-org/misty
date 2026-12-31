import { Eye, EyeOff } from "lucide-react";
import { ComposerStatusRow, IconButton } from "@misty-ui/desktop";
import { useAnyPageLabel, type PageContextInput } from "./anyPageContext";
import { useBuddyPanel } from "./buddyPanelStore";

/** Which page Buddy is told about, and the button that stops it. */
export function AnyPageNote({ context }: { context: PageContextInput }) {
  const label = useAnyPageLabel(context);
  const kept = useBuddyPanel((state) => state.kept);
  const toggleKept = useBuddyPanel((state) => state.toggleKept);
  return (
    <ComposerStatusRow
      icon={kept ? EyeOff : Eye}
      label={kept ? undefined : "Sees"}
      actions={
        <IconButton
          label={kept ? "Share this page" : "Stop sharing this page"}
          onClick={toggleKept}
        >
          {kept ? <Eye /> : <EyeOff />}
        </IconButton>
      }
    >
      {kept ? "This page isn’t shared" : label}
    </ComposerStatusRow>
  );
}
