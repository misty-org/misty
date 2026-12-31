import { useCallback } from "react";
import { Quote, Send } from "lucide-react";
import { IconButton, MenuItem } from "@misty-ui/desktop";
import type { Artifact } from "./artifactTypes";
import { useReviewDraftController } from "@/features/spaces/code-review/ReviewDraftButtons";
import {
  formatArtifactDraft,
  type ReviewDraftMode,
} from "@/features/spaces/code-review/reviewDraftPrompts";

export interface ArtifactPassage {
  excerpt?: string;
  selectionOnly?: boolean;
}

/**
 * Provides Send-to-agent and Quote actions for Space Library pages and review artifacts.
 * Preserves the user's editor/preview selection on toolbar click and never auto-sends.
 */
export function useArtifactReviewDraft({
  artifact,
  title,
  kind,
  readPassage,
}: {
  artifact: Pick<Artifact, "space_id" | "current_version">;
  title: string;
  kind: string;
  readPassage(): ArtifactPassage;
}) {
  const reviewDraft = useReviewDraftController({
    spaceId: artifact.space_id,
  });

  const trigger = useCallback(
    (mode: ReviewDraftMode) => {
      const passage = readPassage();
      const prompt = formatArtifactDraft(
        {
          title,
          kind,
          version: artifact.current_version,
          excerpt: passage.excerpt,
          selectionOnly: passage.selectionOnly,
        },
        mode,
      );
      reviewDraft.start({
        mode,
        title:
          mode === "quote"
            ? passage.selectionOnly
              ? `Quote selection from ${title}`
              : `Quote ${title}`
            : passage.selectionOnly
              ? `Send selection from ${title} to agent`
              : `Send ${title} to agent`,
        prompt,
      });
    },
    [artifact.current_version, kind, readPassage, reviewDraft, title],
  );

  const quote = useCallback(() => trigger("quote"), [trigger]);
  const send = useCallback(() => trigger("send"), [trigger]);

  const tools = reviewDraft.canDraft ? (
    <>
      <IconButton
        label="Quote for agent"
        onMouseDown={(event) => event.preventDefault()}
        onClick={quote}
      >
        <Quote />
      </IconButton>
      <IconButton
        label="Send to agent"
        onMouseDown={(event) => event.preventDefault()}
        onClick={send}
      >
        <Send />
      </IconButton>
    </>
  ) : null;

  const menuItems = reviewDraft.canDraft ? (
    <>
      <MenuItem icon={Quote} label="Quote for agent" onSelect={quote} />
      <MenuItem icon={Send} label="Send to agent" onSelect={send} />
    </>
  ) : null;

  return {
    canDraft: reviewDraft.canDraft,
    quote,
    send,
    tools,
    menuItems,
    dialog: reviewDraft.dialog,
  };
}
