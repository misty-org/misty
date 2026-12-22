import { Bot } from "lucide-react";
import { hasMark, Mark } from "@misty/ui";

export function engineIcon(engine?: string | null) {
  if (!engine) return <Bot />;
  const key = engine.trim().toLowerCase();
  const mark = `engine:${key === "claude-code" ? "claude" : key}`;
  return hasMark(mark) ? <Mark of={mark} /> : <Bot />;
}
