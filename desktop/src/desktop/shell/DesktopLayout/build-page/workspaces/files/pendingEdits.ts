import { hasPendingChatEditsIn } from "@/features/agents/projectRepository";
import { useWorkspaceDrafts } from "./workspaceDrafts";

/** Whether an editor or a chat holds changes to this checkout that aren't on disk yet. */
export function hasPendingEditsIn(checkout: string) {
  return (
    [...useWorkspaceDrafts.getState().drafts.values()].some(
      (draft) => draft.owner.root === checkout,
    ) || hasPendingChatEditsIn(checkout)
  );
}
