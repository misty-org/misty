import type { AgentProfile } from "@/shared/schemas";
import { personTone } from "@/shared/lib/personTone";
import { personInitials } from "@/shared/lib/personInitials";
import { AgentFace, cn, hasMark, type AvatarSize } from "@misty-ui/desktop";

export function AgentAvatar({
  agent,
  large = false,
  compact = false,
  face = false,
  glyph = false,
  size: fixedSize,
  className,
}: {
  agent?: AgentProfile;
  large?: boolean;
  compact?: boolean;
  face?: boolean;
  glyph?: boolean;
  size?: AvatarSize;
  className?: string;
}) {
  const size: AvatarSize =
    fixedSize ?? (large ? "xl" : glyph ? "glyph" : face ? "xs" : compact ? "xs" : "lg");
  const faceClass = cn("agent-avatar", className);
  if (!agent) return <AgentFace size={size} mark="misty" className={faceClass} />;
  const tone = personTone(agent.id);
  const avatar = agent.avatar as { emoji?: unknown } | undefined;
  if (typeof avatar?.emoji === "string" && avatar.emoji) {
    return (
      <AgentFace size={size} tone={tone} className={faceClass}>
        {avatar.emoji}
      </AgentFace>
    );
  }
  const engineMark = agent.engine ? `engine:${agent.engine}` : "";
  if (engineMark && hasMark(engineMark))
    return <AgentFace size={size} mark={engineMark} className={faceClass} />;
  return (
    <AgentFace size={size} tone={tone} className={faceClass}>
      {personInitials(agent.name)}
    </AgentFace>
  );
}
