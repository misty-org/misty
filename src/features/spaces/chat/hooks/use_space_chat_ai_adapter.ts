import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { AiArtifact, AiSurfaceAdapter } from "@/features/agents";
import { chatAiSurface } from "@/features/spaces/chat/chat_agent_ports";
import type { SpaceChatDraft } from "@/features/spaces/chat/composer/use_space_chat_draft";
import { useMemo } from "react";
import { spaceChatConversationPath, spaceChatPath } from "@/features/spaces/chat/chat_route";
import { spaceChatSuggestedActions } from "@/features/spaces/chat/space_chat_ai_actions";

function useNoSurface(_adapter: AiSurfaceAdapter | null) {}

export function useSpaceChatAiAdapter(options: {
  spaceId: string;
  conversationId: string;
  available: boolean;
  canWrite: boolean;
  title?: string;
  messages: SpaceMessage[];
  draft: Pick<SpaceChatDraft, "text" | "setText" | "setReplyToMessageId">;
}) {
  const { spaceId, conversationId, available, canWrite, title, messages } = options;
  const draftText = options.draft.text;
  const setDraftText = options.draft.setText;
  const setDraftReplyToMessageId = options.draft.setReplyToMessageId;
  const aiAdapter = useMemo<AiSurfaceAdapter | null>(() => {
    if (!available) return null;
    const scopeId = conversationId || "everyone";
    const messageDraft = (artifact: AiArtifact) => {
      if (artifact.kind !== "message_draft" || !canWrite || draftText.trim()) {
        return null;
      }
      const operations = artifact.operations as {
        conversation_id?: string;
        text?: string;
        reply_to_message_id?: string;
      };
      if (
        operations.conversation_id !== scopeId ||
        typeof operations.text !== "string" ||
        !operations.text.trim() ||
        operations.text.length > 20_000
      ) {
        return null;
      }
      if (
        operations.reply_to_message_id &&
        !messages.some((message) => message.id === operations.reply_to_message_id)
      ) {
        return null;
      }
      return operations;
    };
    return {
      surfaceId: "space.chat",
      label: title || "Everyone chat",
      getContext: () => [
        {
          kind: "space.chat",
          id: scopeId,
          title: title || "Everyone chat",
          privacy: "shared",
          spaceId,
          href: conversationId
            ? spaceChatConversationPath(spaceId, conversationId)
            : spaceChatPath(spaceId),
          revision: messages[messages.length - 1]?.seq ?? 0,
        },
      ],
      getSuggestedActions: () => spaceChatSuggestedActions,
      canApply: (artifact) => Boolean(messageDraft(artifact)),
      applyArtifact: async (artifact) => {
        const operations = messageDraft(artifact);
        if (!operations) {
          throw new Error(
            "The conversation or composer changed. Ask your agent to regenerate this draft.",
          );
        }
        setDraftText(operations.text!.trim());
        setDraftReplyToMessageId(operations.reply_to_message_id ?? "");
      },
    };
  }, [
    canWrite,
    available,
    conversationId,
    draftText,
    title,
    messages,
    setDraftReplyToMessageId,
    setDraftText,
    spaceId,
  ]);
  const useSurface = chatAiSurface.maybe() ?? useNoSurface;
  useSurface(aiAdapter);
}
