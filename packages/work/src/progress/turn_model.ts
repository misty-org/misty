import type { AiProgressItem } from "../runs/invocation_types";
import { planWaiting, questionWaiting, type TurnView } from "../turns/turn_view";
import { runningStep, stepView } from "./step_view";
import type { ToolKind } from "./tool_words";

export function turnPhrase(props: {
  progress: AiProgressItem[] | undefined;
  engine: TurnView | undefined;
  writing: boolean;
  waitingOnApp?: boolean;
  /** The project's folder, which its files are named from. */
  folder?: string;
}): {
  phrase: string;
  waiting: boolean;
  talking: boolean;
  since?: number;
  /** What sort of step is running, for the line's glyph. */
  kind?: ToolKind;
} {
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
  const running = runningStep(props.progress);
  if (running) {
    const { kind, verb, said, target } = stepView(running, props.folder);
    return {
      phrase: said || (target ? `${verb} ${target}` : verb),
      waiting: false,
      talking: false,
      since: running.startedAt,
      kind,
    };
  }
  if (engine?.background)
    return {
      phrase: `Waiting for ${engine.background} background ${engine.background === 1 ? "task" : "tasks"}`,
      waiting: false,
      talking: false,
    };
  return {
    phrase: props.writing ? "Writing" : "Thinking",
    waiting: false,
    talking: props.writing,
    kind: props.writing ? undefined : "thought",
  };
}
