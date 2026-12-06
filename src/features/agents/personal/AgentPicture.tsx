import type { AgentProfile } from "@/shared/schemas";
import { personTone } from "@/shared/lib/person_tone";
import { personInitials } from "@/shared/lib/person_initials";
import { AgentFace, cn, hasMark, personaTone, type AvatarSize } from "@misty/ui";
import { personaGlyph } from "@/features/agents/personas/persona_glyph";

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
    fixedSize ?? (large ? "xl" : glyph ? "glyph" : face ? "sm" : compact ? "xs" : "lg");
  const faceClass = cn("agent-avatar", className);
  if (!agent) return <AgentFace size={size} mark="misty" className={faceClass} />;
  const tone = personTone(agent.id);
  const avatar = agent.avatar as
    { kind?: unknown; persona?: unknown; division?: unknown; emoji?: unknown } | undefined;
  if (avatar?.kind === "persona" && typeof avatar.persona === "string") {
    const persona = { id: avatar.persona, divisionId: String(avatar.division ?? "") };
    return (
      <AgentFace
        size={size}
        icon={personaGlyph(persona)}
        color={personaTone(persona.id)}
        className={faceClass}
      />
    );
  }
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
