import { ContextRing } from "@misty-ui/desktop";
import { UsageGlance } from "@/features/agents/context-panel/ActivitySessionSections";
import { useChatUsage, useContextBreakdown } from "@/features/agents/context-panel/chatSession";

/**
 * What a chat has used, in every composer's bar: how full the context is, and pressed, that
 * and what is left of the plan.
 */
export function ComposerUsage({
  conversationId,
  engine = "",
  hostId,
}: {
  /** Empty before the first message. */
  conversationId: string;
  engine?: string;
  /** The other computer the agent runs on, whose sign-in the plan's limits belong to. */
  hostId?: string;
}) {
  const usage = useChatUsage();
  const breakdown = useContextBreakdown(conversationId, engine, usage.replies);
  const used = breakdown?.used || usage.used;
  const window = breakdown?.window || usage.window;
  return (
    <ContextRing used={used} window={window}>
      <UsageGlance used={used} window={window} engine={engine} hostId={hostId} />
    </ContextRing>
  );
}
