import { Avatar, AvatarFallback, AvatarImage, type AvatarSize } from "@misty/ui";
import { AgentAvatar, personTone, usePersonalAgentsStore } from "@/features/agents";
import { personInitials } from "@/shared/lib/person_initials";
import type { AgentProfile } from "@/shared/schemas";

export function ChatAvatar(props: {
  id: string;
  name: string;
  src?: string;
  size?: AvatarSize;
  outline?: string;
}) {
  return (
    <Avatar size={props.size} tone={personTone(props.id)} outline={props.outline}>
      {props.src ? <AvatarImage src={props.src} alt="" /> : null}
      <AvatarFallback>{personInitials(props.name)}</AvatarFallback>
    </Avatar>
  );
}

export function ChatAgentAvatar(props: {
  agentId?: string;
  name: string;
  avatar?: Record<string, unknown>;
  size?: AvatarSize;
}) {
  const agent = usePersonalAgentsStore((state) =>
    props.agentId ? state.agents.find((item) => item.id === props.agentId) : undefined,
  );
  if (agent) return <AgentAvatar agent={agent} size={props.size ?? "default"} />;
  if (props.agentId && props.avatar)
    return (
      <AgentAvatar
        agent={{ id: props.agentId, name: props.name, avatar: props.avatar } as AgentProfile}
        size={props.size ?? "default"}
      />
    );
  return <ChatAvatar id={props.agentId || props.name} name={props.name} size={props.size} />;
}
