import type { AiProgressItem } from "@/features/agents/runs/invocations/invocation_types";
import type { EngineTurn } from "@/features/agents/conversations/view/engine/engine_turn_store";
import { stepArgs, stepSaid, stepTarget, toolParts } from "./progress_timeline";

export function turnPhrase(props: {
  progress: AiProgressItem[] | undefined;
  engine: EngineTurn | undefined;
  writing: boolean;
  waitingOnApp?: boolean;
}): { phrase: string; waiting: boolean; talking: boolean; since?: number } {
  const { engine } = props;
  if (props.waitingOnApp || engine?.asks.some((ask) => !ask.settled))
    return { phrase: "Waiting for you", waiting: true, talking: false };
  if (engine?.plan?.complete && engine.plan.status === "awaiting_review")
    return { phrase: "Waiting for you to review the plan", waiting: true, talking: false };
  if (engine?.retry)
    return {
      phrase: `Retrying, attempt ${engine.retry.attempt}${engine.retry.max ? ` of ${engine.retry.max}` : ""}`,
      waiting: false,
      talking: false,
    };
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
