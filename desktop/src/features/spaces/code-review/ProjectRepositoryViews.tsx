import { issueTask } from "@misty/work/git/issueDraft";
import { GithubProjectButton } from "./GithubProjectButton";
import { useState } from "react";
import { formatForgeError } from "@misty/work/git/forgeWords";
import { useUserStore } from "@/features/account/core";
import { useProfileWindowStore } from "@/features/app-windows";
import type { LocalTrackerTarget as TrackerTarget } from "@misty/work/git/trackerPages";
import { trackerProvider } from "@misty/work/tasks/teamSource";
import { WorkbenchTrackerInbox } from "@/features/spaces/tasks/trackers/TrackerInbox";
import { ExternalLink, GitBranch } from "lucide-react";
import {
  Button,
  ButtonStack,
  FramedBar,
  IconButton,
  RowGroup,
  Text,
  notify,
} from "@misty-ui/desktop";
import { useCheckoutPicker, useRepositoryKey } from "./useCheckoutPicker";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { repositoryForgeAPI, type ForgeIssue } from "@/features/agents/projectRepository";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import { ProjectIssuesView } from "./ProjectIssuesView";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { type SpaceTeam } from "@misty/work/tasks/taskTypes";
import {
  shortRepoName,
  repoWebUrl,
  useProjectCheckout,
  useProjectRepositoryStore,
} from "./projectRepositoryStore";

export type ProjectRepoSurface = "issues" | "prs";

export type StartRepositoryWorkspace = (source: {
  teamId: string;
  checkout: string;
  type: "issue" | "pr";
  number: number;
  title: string;
  headSha?: string;
}) => void;

export function ProjectRepositoryViews(props: Parameters<typeof ScopedProjectRepositoryViews>[0]) {
  const key = useRepositoryKey(props.spaceId, props.team);
  return <ScopedProjectRepositoryViews key={key} {...props} />;
}

function ScopedProjectRepositoryViews({
  spaceId,
  team,
  surface,
  onOpenSettings,
  onTaskCreated,
  startRepositoryWorkspace,
  initialItem,
}: {
  spaceId: string;
  team: SpaceTeam;
  surface: ProjectRepoSurface;
  onOpenSettings(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  initialItem?: TrackerTarget;
  onTaskCreated?: (taskId: string) => void;
}) {
  const checkout = useProjectCheckout(team.id);
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  const owns = useProjectRepositoryStore((state) => state.owns(account, spaceId, profile));
  const [reading, setReading] = useState<string | null>(null);
  const provider = trackerProvider(team.repository_url);
  const teamTable =
    provider === "GitHub" &&
    account &&
    owns &&
    team.space_id === spaceId &&
    !team.archived_at &&
    team.repository_url ? (
      <GithubProjectButton
        key={JSON.stringify([account, profile, spaceId, team.id, team.repository_url])}
        account={account}
        profile={profile}
        spaceId={spaceId}
        remote={team.repository_url}
      />
    ) : null;
  const browseKey = JSON.stringify([surface, team.repository_url]);
  const {
    picking: busy,
    cloneRepo,
    locateFolder,
  } = useCheckoutPicker(team, repositoryForgeAPI.clone);

  const createTaskFromIssue = async (issue: ForgeIssue) => {
    try {
      const created = await tasksAPI.createTask(spaceId, {
        team_id: team.id,
        ...issueTask(issue),
      });
      notify({ message: `Created task ${created.key}.` });
      onTaskCreated?.(created.id);
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Couldn't create task."),
        tone: "error",
      });
    }
  };

  const webUrl = team.repository_url ? repoWebUrl(team.repository_url) : null;
  const repoLabel = team.repository_url ? shortRepoName(team.repository_url) : "";
  const branchLabel = team.repository_default_branch || "";

  if (!team.repository_url && !checkout) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <div className="@container w-full max-w-md">
          <RowGroup className="gap-4 p-5">
            <div className="flex flex-col gap-1">
              <Text size="page" weight="semibold" tone="bright">
                No repository linked
              </Text>
              <Text size="meta" tone="muted" wrap>
                Link a Git repository to see its pull requests and issues right inside this team.
              </Text>
            </div>
            <div className="flex items-center gap-2">
              <Button variant="primary" onClick={onOpenSettings}>
                Link repository
              </Button>
            </div>
          </RowGroup>
        </div>
      </div>
    );
  }

  if (!checkout && provider && reading === browseKey) {
    return (
      <>
        <div className="flex min-w-0 items-center justify-between gap-2">
          <Text weight="medium" className="min-w-0">
            {repoLabel}
          </Text>
          <Button variant="quiet" onClick={() => setReading(null)}>
            Repository setup
          </Button>
        </div>
        <WorkbenchTrackerInbox
          spaceId={spaceId}
          teams={[team]}
          source={surface}
          refresh={0}
          providerOnly
          onTeam={() => setReading(null)}
        />
      </>
    );
  }

  if (!checkout && team.repository_url) {
    return (
      <section
        aria-label="Repository setup"
        className="flex h-full min-h-0 flex-1 flex-col overflow-hidden"
      >
        <FramedBar
          size="tools"
          start={
            <div className="flex min-w-0 items-center gap-2">
              <Text bare tone="muted" className="shrink-0">
                <GitBranch aria-hidden="true" />
              </Text>
              <Text size="control" weight="medium" tone="bright" full>
                {repoLabel}
              </Text>
              {branchLabel ? (
                <Text size="meta" tone="muted">
                  {branchLabel}
                </Text>
              ) : null}
            </div>
          }
        >
          {webUrl ? (
            <IconButton
              label="Open repository in browser"
              onClick={() => void openExternalLink(webUrl)}
            >
              <ExternalLink />
            </IconButton>
          ) : null}
        </FramedBar>
        <div className="flex min-h-0 flex-1 items-center justify-center p-6">
          <div className="@container w-full max-w-md">
            <RowGroup className="gap-4 p-5">
              <div className="flex flex-col gap-1">
                <Text size="page" weight="semibold" tone="bright">
                  {provider ? repoLabel : `Clone ${repoLabel}`}
                </Text>
                <Text size="meta" tone="muted" wrap>
                  {team.repository_url}
                </Text>
                <Text size="meta" tone="muted" wrap className="pt-1">
                  {provider
                    ? "Browse with your provider account. Items open in your browser. Link a checkout to review and make changes in Misty."
                    : "Clone a local copy or choose an existing folder on this device to view the repository."}
                </Text>
              </div>
              {provider && (
                <ButtonStack>
                  <Button variant="primary" disabled={busy} onClick={() => setReading(browseKey)}>
                    Read from {provider}
                  </Button>
                </ButtonStack>
              )}
              {teamTable}
              <ButtonStack row>
                <Button
                  variant={provider ? "secondary" : "primary"}
                  disabled={busy}
                  onClick={() => void cloneRepo()}
                >
                  Clone repository
                </Button>
                <Button variant="secondary" disabled={busy} onClick={() => void locateFolder()}>
                  Locate folder
                </Button>
              </ButtonStack>
            </RowGroup>
          </div>
        </div>
      </section>
    );
  }

  if (!checkout) return null;

  const trackerProject =
    !initialItem &&
    team.space_id === spaceId &&
    !team.archived_at &&
    (provider || !team.repository_url)
      ? team
      : undefined;

  if (surface === "prs") {
    return (
      <ProjectPullRequestsView
        spaceId={team.space_id === spaceId && !team.archived_at ? spaceId : undefined}
        initialItem={initialItem}
        trackerProject={trackerProject}
        teamTable={teamTable}
        key={checkout}
        onStartWorkspace={
          startRepositoryWorkspace && team.space_id === spaceId && !team.archived_at
            ? (pr) =>
                startRepositoryWorkspace({
                  teamId: team.id,
                  checkout,
                  type: "pr",
                  number: pr.number,
                  title: pr.title,
                  headSha: pr.headSha ?? undefined,
                })
            : undefined
        }
        checkout={checkout}
        repoLabel={repoLabel}
        defaultBranch={branchLabel}
        webUrl={webUrl}
      />
    );
  }

  return (
    <ProjectIssuesView
      spaceId={spaceId}
      initialItem={initialItem}
      trackerProject={trackerProject}
      teamTable={teamTable}
      checkout={checkout}
      repoLabel={repoLabel}
      webUrl={webUrl}
      key={JSON.stringify([spaceId, team.id, checkout])}
      onStartWorkspace={
        startRepositoryWorkspace && team.space_id === spaceId && !team.archived_at
          ? (issue) =>
              startRepositoryWorkspace({
                teamId: team.id,
                checkout,
                type: "issue",
                number: issue.number,
                title: issue.title,
              })
          : undefined
      }
      onCreateTask={createTaskFromIssue}
    />
  );
}
