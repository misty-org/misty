import type { AiProgressItem } from "@/features/agents/runs/invocations/invocation_types";
import { planWaiting, questionWaiting, type TurnView } from "@/features/agents/turns/turn_view";
import { stepArgs, stepSaid, stepTarget, toolParts } from "./progress_timeline";

export function turnPhrase(props: {
  progress: AiProgressItem[] | undefined;
  engine: TurnView | undefined;
  writing: boolean;
  waitingOnApp?: boolean;
}): { phrase: string; waiting: boolean; talking: boolean; since?: number } {
  const { engine } = props;
  if (props.waitingOnApp || engine?.approvals.length || engine?.questions.some(questionWaiting))
    return { phrase: "Waiting for you", waiting: true, talking: false };
  if (engine && planWaiting(engine.plan))
    return { phrase: "Waiting for you to review the plan", waiting: true, talking: false };
  if (engine?.retry) {
    const base = `Retrying, attempt ${engine.retry.attempt}${engine.retry.max ? ` of ${engine.retry.max}` : ""}`;
    const reason = engine.retry.message?.trim();
    return {
      phrase: reason ? `${base} — ${reason}` : base,
      waiting: false,
      talking: false,
    };
  }
  if (engine?.compacting)
    return { phrase: "Compacting the conversation", waiting: false, talking: false };
  const running = [...(props.progress ?? [])]
    .reverse()
    .find((item) => item.type === "tool" && item.state === "running");
  if (running?.type === "tool") {
    const said = stepSaid(running);
    const { verb, subject } = toolParts(running.name, true, stepArgs(running));
    const target = stepTarget(running) || subject;
    return {
      phrase: said || (target ? `${verb} ${target}` : verb),
      waiting: false,
      talking: false,
      since: running.startedAt,
    };
  }
  if (engine?.background)
    return {
      phrase: `Waiting for ${engine.background} background ${engine.background === 1 ? "task" : "tasks"}`,
      waiting: false,
      talking: false,
    };
  return { phrase: props.writing ? "Writing" : "Thinking", waiting: false, talking: true };
}
