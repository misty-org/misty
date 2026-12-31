import { ClipboardCheck, Footprints } from "lucide-react";
import { IconButton, notify } from "@misty-ui/desktop";
import { WORKFLOW_SKILL_MAP } from "@misty/work/composer/workflowSkills";
import { spaceWindow } from "@/features/app-windows";
import { commentDraftPort } from "@/shared/lib/commentDraftPort";

/** Puts a prompt about the changed files in the chat's draft: a walkthrough, or a review. */
export function ChangesPromptButtons({
  conversationId,
  paths,
  folderPath,
}: {
  conversationId: string;
  paths: readonly string[];
  folderPath?: string;
}) {
  return (
    <>
      <IconButton
        label="Guided walkthrough of changes"
        onClick={() => {
          const summary = paths.slice(0, 40).join(", ");
          const prompt = WORKFLOW_SKILL_MAP.walkthrough!.buildPrompt(
            `Changed files (${paths.length}): ${summary}`,
            {
              spaceId: spaceWindow().spaceId,
              folderPath,
            },
          );
          const port = commentDraftPort.maybe();
          if (port) {
            void Promise.resolve(
              port.insertDraft(conversationId, prompt, { navigate: false }),
            ).then(() => notify({ message: "Walkthrough prompt placed in this chat's draft." }));
          }
        }}
      >
        <Footprints />
      </IconButton>
      <IconButton
        label="Review changes (save Review artifact)"
        onClick={() => {
          const summary = paths.slice(0, 40).join(", ");
          const prompt = WORKFLOW_SKILL_MAP.review!.buildPrompt(
            `Code changes (${paths.length} files): ${summary}`,
            {
              spaceId: spaceWindow().spaceId,
              folderPath,
            },
          );
          const port = commentDraftPort.maybe();
          if (port) {
            void Promise.resolve(
              port.insertDraft(conversationId, prompt, { navigate: false }),
            ).then(() => notify({ message: "Review prompt placed in this chat's draft." }));
          }
        }}
      >
        <ClipboardCheck />
      </IconButton>
    </>
  );
}
