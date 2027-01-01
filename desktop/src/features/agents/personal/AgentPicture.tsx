import type { AgentProfile } from "@shared/schemas";
import { personTone } from "@shared/lib/personTone";
import { personInitials } from "@shared/lib/personInitials";
import { AgentFace, hasMark, type AvatarSize } from "@misty-ui/desktop";

export function AgentAvatar({ agent, size = "lg" }: { agent?: AgentProfile; size?: AvatarSize }) {
  if (!agent) return <AgentFace size={size} mark="misty" className="agent-avatar" />;
  const tone = personTone(agent.id);
  const avatar = agent.avatar as { emoji?: unknown } | undefined;
  if (typeof avatar?.emoji === "string" && avatar.emoji) {
    return (
      <AgentFace size={size} tone={tone} className="agent-avatar">
        {avatar.emoji}
      </AgentFace>
    );
  }
  const engineMark = agent.engine ? `engine:${agent.engine}` : "";
  if (engineMark && hasMark(engineMark))
    return <AgentFace size={size} mark={engineMark} className="agent-avatar" />;
  return (
    <AgentFace size={size} tone={tone} className="agent-avatar">
      {personInitials(agent.name)}
    </AgentFace>
  );
}
