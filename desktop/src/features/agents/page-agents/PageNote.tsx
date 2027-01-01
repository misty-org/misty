import { Eye, EyeOff } from "lucide-react";
import { ComposerStatusRow, IconButton } from "@misty-ui/desktop";
import { toggleKept, useKeptPages } from "./pageAgentsStore";
import { usePageLabel } from "./pageContext";
import type { AgentsPage } from "./pageWorkspace";

/** Says what the agent is told about the page with the next message, and lets the person keep it back. */
export function PageNote({ page }: { page: AgentsPage }) {
  const label = usePageLabel(page);
  const kept = useKeptPages((state) => Boolean(state[page]));
  return (
    <ComposerStatusRow
      icon={kept ? EyeOff : Eye}
      label={kept ? undefined : "Sees"}
      actions={
        <IconButton
          label={kept ? "Share this page" : "Stop sharing this page"}
          onClick={() => toggleKept(page)}
        >
          {kept ? <Eye /> : <EyeOff />}
        </IconButton>
      }
    >
      {kept ? "This page isn’t shared" : label}
    </ComposerStatusRow>
  );
}
