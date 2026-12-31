import { ChannelWelcome } from "@misty-ui/desktop";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentPicture";

export function AgentWelcome({ agent, line }: { agent?: AgentProfile; line: string }) {
  return (
    <div className="mx-auto w-full max-w-209 px-4">
      <ChannelWelcome
        mark={<AgentAvatar agent={agent} size="lg" />}
        title={agent?.name || "Misty"}
        line={line}
      />
    </div>
  );
}
