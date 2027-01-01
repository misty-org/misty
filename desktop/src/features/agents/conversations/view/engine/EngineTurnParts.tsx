import type { TurnView } from "@misty/agent-kit/turns/turnView";
import { EnginePlanReview } from "./EnginePlanReview";
import { EngineQuestionCard } from "./EngineQuestionCard";

export function EngineAsks(props: {
  runId: string;
  turn: TurnView;
  conversationId?: string;
  onSend?: (prompt: string) => void;
}) {
  const { turn } = props;
  const plan = turn.plan && (turn.plan.markdown.trim() || !turn.ended) ? turn.plan : undefined;
  if (!turn.questions.length && !plan) return null;
  return (
    <div className="grid gap-3">
      {turn.questions.map((item) => (
        <EngineQuestionCard
          key={item.id}
          runId={props.runId}
          item={item}
          conversationId={props.conversationId}
        />
      ))}
      {plan ? (
        <EnginePlanReview
          key={plan.id}
          item={plan}
          ended={turn.ended}
          conversationId={props.conversationId}
          onSend={props.onSend}
        />
      ) : null}
    </div>
  );
}
