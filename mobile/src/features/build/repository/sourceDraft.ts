import { checkFixTarget, buildFixBrokenChecksPrompt } from "@misty/core/git/checkFixPrompt";
import { itemRemote } from "@misty/core/git/forgeItems";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import type { DraftContext } from "@misty/core/git/sourceDrafts";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { askAgent } from "@/features/build/AskAgent";
import { workspaceGone } from "@/state/asked";
import { useStore } from "@/state/store";
import { forgeAt } from "./reviewStore";

/** Opens a message that asks an agent to write something, the way the workspace's computer is set to have it written. */
export async function askForDraft(workspaceId: string, draft: DraftContext) {
  const { workspaces, computers } = useStore.getState();
  const computer = computers.find((each) => each.id === workspaces.find((item) => item.id === workspaceId)?.computerId);
  if (!computer) throw new Error(`${workspaceGone}.`);
  const { prompt } = await askApp(computer.id, "git.changes", { workspace: workspaceId, scope: "staged", draft });
  if (!prompt) throw new Error(`Update Misty on ${computer.name} to do this.`);
  askAgent(workspaceId, prompt);
}

/** Whether an agent can be asked to look into a pull request's failed checks. */
export function canFixChecks(pull: ForgePullRequest) {
  const remote = itemRemote(pull.url, pull.number);
  return Boolean(remote && checkFixTarget(pull, remote));
}

/** Opens a message about the failed checks, as they are now and for the revision that is shown. */
export async function askForCheckFix(workspaceId: string, folder: string, pull: ForgePullRequest) {
  const { number, url, headSha } = pull;
  const remote = itemRemote(url, number);
  if (!remote) throw new Error("Refresh this pull request first.");
  const now = await forgeAt(folder)
    .trackerPullRequest("", "", remote, "open", { number, url })
    .catch(() => {
      throw new Error("Couldn’t verify this pull request. Check access and refresh the review.");
    });
  const target = checkFixTarget(now, remote);
  if (!target || target.sha !== headSha) throw new Error("The pull request or failed checks changed. Refresh the review before opening a draft.");
  askAgent(workspaceId, buildFixBrokenChecksPrompt(target));
}
