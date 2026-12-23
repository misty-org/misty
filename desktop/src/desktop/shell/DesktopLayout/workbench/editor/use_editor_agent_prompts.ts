import { useCallback } from "react";
import type { CommitGraphEntry } from "@misty/ui";
import type {
  EditorBlockId,
  EditorInlineFallbackRequest,
  EditorSelectionContext,
} from "@/features/editor";
import { queueWaitingDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/work_draft";

function formatLineRange(path: string, startLine: number, endLine: number): string {
  return startLine === endLine ? `${path}:${startLine}` : `${path}:${startLine}-${endLine}`;
}

/**
 * Injects code/git prompts into the Editor's Agent block without auto-sending, working across
 * both new chats and live sessions via `queueWaitingDraft`.
 */
export function useEditorAgentPrompts({
  scope,
  workspaceId,
  showBlock,
  focusComposer,
}: {
  scope: string;
  workspaceId: string;
  showBlock(block: EditorBlockId): void;
  focusComposer(): void;
}) {
  const inject = useCallback(
    (text: string) => {
      showBlock("agent");
      queueWaitingDraft(scope, workspaceId, text);
      focusComposer();
    },
    [focusComposer, scope, showBlock, workspaceId],
  );

  const explainCommit = useCallback(
    (commit: CommitGraphEntry) => {
      inject(`Explain what commit ${commit.shortSha} (“${commit.subject}”) changed and why.`);
    },
    [inject],
  );

  const askSelection = useCallback(
    (selection: EditorSelectionContext) => {
      const ref = formatLineRange(selection.path, selection.startLine, selection.endLine);
      const excerpt = selection.text.trim();
      const body = excerpt ? `In \`${ref}\`:\n\`\`\`\n${excerpt}\n\`\`\`\n` : `About \`${ref}\`: `;
      inject(body);
    },
    [inject],
  );

  const inlineEditFallback = useCallback(
    (request: EditorInlineFallbackRequest) => {
      const ref = formatLineRange(request.path, request.startLine, request.endLine);
      const excerpt = request.text.trim();
      const body = excerpt
        ? `Edit \`${ref}\`:\n${request.instruction}\n\n\`\`\`\n${excerpt}\n\`\`\``
        : `Edit \`${ref}\`: ${request.instruction}`;
      inject(body);
    },
    [inject],
  );

  return { explainCommit, askSelection, inlineEditFallback };
}
