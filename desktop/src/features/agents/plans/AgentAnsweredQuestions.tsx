import { StatusRow, StatusTable } from "@/features/agents/progress/StatusTable";
import { useCollaborationStore } from "./store";
import type { AgentQuestionSet } from "@misty/work/plans/plan_types";

const noSets: AgentQuestionSet[] = [];

export function AgentAnsweredQuestions({
  conversationId,
  invocationId,
}: {
  conversationId: string;
  invocationId?: string;
}) {
  const sets = useCollaborationStore(
    (s) => s.byConversation[conversationId]?.questionSets ?? noSets,
  );
  if (!invocationId) return null;
  const answered = sets.filter(
    (set) => set.runId === invocationId && set.state === "answered" && !set.handedOff,
  );
  if (!answered.length) return null;
  return (
    <>
      {answered.map((set) => (
        <StatusTable key={set.id} label="You answered">
          {set.questions.map((question, index) => {
            const answer = set.answers?.[index];
            const parts = [...(answer?.selected ?? []), ...(answer?.other ? [answer.other] : [])];
            return (
              <StatusRow
                key={question.header + index}
                state="done"
                verb="You answered"
                meta={parts.join("; ")}
              >
                {question.header}
              </StatusRow>
            );
          })}
        </StatusTable>
      ))}
    </>
  );
}
