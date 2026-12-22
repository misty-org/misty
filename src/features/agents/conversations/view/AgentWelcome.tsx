import { ChannelWelcome } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentPicture";

export function AgentWelcome({ agent, line }: { agent?: AgentProfile; line: string }) {
  return (
    <div className="px-4">
      <ChannelWelcome
        mark={<AgentAvatar agent={agent} size="lg" />}
        title={agent?.name || "Misty"}
        line={line}
      />
    </div>
  );
}
