import { ChannelWelcome } from "@misty/ui";
import { AgentAvatar } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { WorkbenchOnboarding } from "./BuildOnboarding";
import type { workspaceAgentProfile } from "./workspaces/workspace_agent_profile";

/** An empty thread: where it is, and the first steps when it is new. */
export function BuildThreadWelcome({
  profile,
  folderName,
  branch,
  engineLabel,
  fresh,
}: {
  profile: ReturnType<typeof workspaceAgentProfile>;
  folderName: string;
  branch?: string;
  engineLabel: string;
  fresh: boolean;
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
      {fresh ? (
        <div className="mx-auto mt-4 w-full max-w-xl empty:hidden">
          <WorkbenchOnboarding
            onOpen={(view) => {
              if (view.route) requestOpenRoute(view.route);
            }}
          />
        </div>
      ) : null}
    </div>
  );
}
