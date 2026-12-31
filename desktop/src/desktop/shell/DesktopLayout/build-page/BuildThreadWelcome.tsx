import { ChannelWelcome } from "@misty-ui/desktop";
import { AgentAvatar } from "@/features/agents";
import type { workspaceAgentProfile } from "./workspaces/workspaceAgentProfile";

/** An empty thread welcome header. */
export function BuildThreadWelcome({
  profile,
  folderName,
  branch,
  engineLabel,
}: {
  profile: ReturnType<typeof workspaceAgentProfile>;
  folderName: string;
  branch?: string;
  engineLabel: string;
  fresh?: boolean;
}) {
  return (
    <div className="px-4">
      <ChannelWelcome
        mark={<AgentAvatar agent={profile} size="lg" />}
        title={folderName}
        line={
          branch
            ? `Ready on ${branch}. Ask ${engineLabel} to build, fix, or explain anything here.`
            : `Ask ${engineLabel} to build, fix, or explain anything in this folder.`
        }
      />
    </div>
  );
}
