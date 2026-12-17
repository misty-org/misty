import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { ErrorState, IconButton, PaneLoading, Text } from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import type { SpaceProject } from "./task_types";
import { ProjectIssuesView } from "./ProjectIssuesView";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { reviewRemote, type ReviewRemote } from "./review_remote";

export function WorkspaceForgeView({
  checkout,
  trackerProject,
  spaceId,
  panel,
  canSwitch,
  onBack,
}: {
  checkout: string;
  spaceId?: string;
  trackerProject?: SpaceProject;
  panel: "prs" | "issues";
  canSwitch(): boolean;
  onBack(): void;
}) {
  const [remote, setRemote] = useState<ReviewRemote | null>();
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    setRemote(undefined);
    void repositoryForgeAPI.remoteInfo(checkout).then(
      (info) => {
        if (live) setRemote(reviewRemote(info.url, info.defaultBranch));
      },
      () => {
        if (live) setRemote(null);
      },
    );
    return () => {
      live = false;
    };
  }, [checkout, attempt]);
  const project =
    trackerProject?.repository_url &&
    trackerProject.space_id === spaceId &&
    !trackerProject.archived_at &&
    remote &&
    reviewRemote(trackerProject.repository_url, "")?.webUrl.toLowerCase() ===
      remote.webUrl.toLowerCase()
      ? trackerProject
      : undefined;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b px-3 py-1.5">
        <IconButton label="Back to changes" onClick={onBack}>
          <ArrowLeft />
        </IconButton>
        <Text size="control" weight="medium">
          {panel === "prs" ? "Pull requests" : "Issues"}
        </Text>
        {remote && (
          <Text size="meta" tone="muted" full>
            {remote.repoLabel}
          </Text>
        )}
      </div>
      {remote === undefined ? (
        <PaneLoading inline label="Reading repository" />
      ) : remote === null ? (
        <ErrorState
          title="Repository unavailable"
          line="Use a GitHub or GitLab origin with SSH or a credential-free HTTPS URL."
          action={{ label: "Try again", onClick: () => setAttempt((value) => value + 1) }}
        />
      ) : panel === "prs" ? (
        <ProjectPullRequestsView
          spaceId={spaceId}
          trackerProject={project}
          checkout={checkout}
          {...remote}
          canSwitch={canSwitch}
        />
      ) : (
        <ProjectIssuesView
          spaceId={spaceId}
          trackerProject={project}
          checkout={checkout}
          repoLabel={remote.repoLabel}
          webUrl={remote.webUrl}
        />
      )}
    </div>
  );
}
