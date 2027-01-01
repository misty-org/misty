import { AgentLogo, Mark, glyphSize } from "@misty-ui/desktop";

/** Draws the official mark for each usage provider (engine logo or brand mark for API gateways). */
export function engineIcon(id: string, size: number | string = glyphSize.compact) {
  if (id === "openrouter" || id === "huggingface") {
    return <Mark of={id} size={size} />;
  }
  return <AgentLogo agent={id} size={size} />;
}
