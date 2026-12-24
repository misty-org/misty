import { Bot } from "lucide-react";
import { hasMark, Mark } from "@misty/ui";
import { agentIdOf } from "@misty/work/engines/engine_names";

export function engineIcon(engine?: string | null) {
  if (!engine) return <Bot />;
  const mark = `engine:${agentIdOf(engine)}`;
  return hasMark(mark) ? <Mark of={mark} /> : <Bot />;
}
