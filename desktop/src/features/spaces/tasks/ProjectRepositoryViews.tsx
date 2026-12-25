import { issueTask } from "@misty/work/git/issue_draft";
import { GithubProjectButton } from "./GithubProjectButton";
import { useState } from "react";
import { formatForgeError } from "@misty/work/git/forge_words";
import { useUserStore } from "@/features/account/core";
import { useProfileWindowStore } from "@/features/app-windows";
import type { LocalTrackerTarget as TrackerTarget } from "@misty/work/git/tracker_pages";
import { trackerProvider } from "@misty/work/tasks/project_source";
import { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import { ExternalLink, GitBranch } from "lucide-react";
import { Button, ButtonStack, FramedBar, IconButton, RowGroup, Text, notify } from "@misty/ui";
import { useCheckoutPicker, useRepositoryKey } from "./use_checkout_picker";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { repositoryForgeAPI, type ForgeIssue } from "@/features/agents/project_repository";
import { ProjectCommitsView } from "./ProjectCommitsView";
import { tasksAPI } from "./tasks_api";
import { ProjectDiffsView } from "./ProjectDiffsView";
import { ProjectIssuesView } from "./ProjectIssuesView";
import { ProjectPullRequestsView } from "./ProjectPullRequestsView";
import { type SpaceProject } from "@misty/work/tasks/task_types";
import {
  shortRepoName,
  repoWebUrl,
  useProjectCheckout,
  useProjectRepositoryStore,
} from "./project_repository_store";

export type ProjectRepoSurface = "diffs" | "issues" | "prs" | "commits";

export type StartRepositoryWorkspace = (source: {
  projectId: string;
  checkout: string;
  type: "issue" | "pr";
  number: number;
  title: string;
  headSha?: string;
}) => void;

export function ProjectRepositoryViews(props: Parameters<typeof ScopedProjectRepositoryViews>[0]) {
  const key = useRepositoryKey(props.spaceId, props.project);
  return <ScopedProjectRepositoryViews key={key} {...props} />;
}

function ScopedProjectRepositoryViews({
  spaceId,
  project,
  surface,
  onOpenSettings,
  onTaskCreated,
  startRepositoryWorkspace,
  initialItem,
}: {
  spaceId: string;
  project: SpaceProject;
  surface: ProjectRepoSurface;
  onOpenSettings(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  initialItem?: TrackerTarget;
  onTaskCreated?: (taskId: string) => void;
}) {
  const checkout = useProjectCheckout(project.id);
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  const owns = useProjectRepositoryStore((state) => state.owns(account, spaceId, profile));
  const [reading, setReading] = useState<string | null>(null);
  const provider =
    surface === "issues" || surface === "prs" ? trackerProvider(project.repository_url) : null;
  const projectTable =
    provider === "GitHub" &&
    account &&
    owns &&
    project.space_id === spaceId &&
    !project.archived_at &&
    project.repository_url ? (
      <GithubProjectButton
        key={JSON.stringify([account, profile, spaceId, project.id, project.repository_url])}
        account={account}
        profile={profile}
        spaceId={spaceId}
        remote={project.repository_url}
      />
    ) : null;
  const browseKey = JSON.stringify([surface, project.repository_url]);
  const {
    picking: busy,
    cloneRepo,
    locateFolder,
  } = useCheckoutPicker(project, repositoryForgeAPI.clone);

  const createTaskFromIssue = async (issue: ForgeIssue) => {
    try {
      const created = await tasksAPI.createTask(spaceId, {
        project_id: project.id,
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

  const webUrl = project.repository_url ? repoWebUrl(project.repository_url) : null;
  const repoLabel = project.repository_url ? shortRepoName(project.repository_url) : "";
  const branchLabel = project.repository_default_branch || "";

  if (!project.repository_url && !checkout) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        <div className="@container w-full max-w-md">
          <RowGroup className="gap-4 p-5">
            <div className="flex flex-col gap-1">
              <Text size="page" weight="semibold" tone="bright">
                No repository linked
              </Text>
              <Text size="meta" tone="muted" wrap>
                Link a Git repository to inspect diffs, pull requests, issues, and commit history
                right inside this project.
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

  if (
    !checkout &&
    provider &&
    reading === browseKey &&
    (surface === "issues" || surface === "prs")
  ) {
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
          projects={[project]}
          source={surface}
          refresh={0}
          providerOnly
          onProject={() => setReading(null)}
        />
      </>
    );
  }

  if (!checkout && project.repository_url) {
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
                  {project.repository_url}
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
              {projectTable}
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

  if (surface === "diffs" && checkout) {
    return (
      <ProjectDiffsView
        trackerProject={project}
        workspaceAccount={
          owns && project.space_id === spaceId && !project.archived_at ? account : undefined
        }
        spaceId={project.space_id === spaceId && !project.archived_at ? spaceId : undefined}
        checkout={checkout}
        repoLabel={repoLabel}
        defaultBranch={branchLabel}
        webUrl={webUrl}
      />
    );
  }

  const trackerProject =
    !initialItem &&
    project.space_id === spaceId &&
    !project.archived_at &&
    (provider || !project.repository_url)
      ? project
      : undefined;

  if (surface === "prs" && checkout) {
    return (
      <ProjectPullRequestsView
        spaceId={project.space_id === spaceId && !project.archived_at ? spaceId : undefined}
        initialItem={initialItem}
        trackerProject={trackerProject}
        projectTable={projectTable}
        key={checkout}
        onStartWorkspace={
          startRepositoryWorkspace && project.space_id === spaceId && !project.archived_at
            ? (pr) =>
                startRepositoryWorkspace({
                  projectId: project.id,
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

  if (surface === "issues" && checkout) {
    return (
      <ProjectIssuesView
        spaceId={spaceId}
        initialItem={initialItem}
        trackerProject={trackerProject}
        projectTable={projectTable}
        checkout={checkout}
        repoLabel={repoLabel}
        webUrl={webUrl}
        key={JSON.stringify([spaceId, project.id, checkout])}
        onStartWorkspace={
          startRepositoryWorkspace && project.space_id === spaceId && !project.archived_at
            ? (issue) =>
                startRepositoryWorkspace({
                  projectId: project.id,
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

  return checkout ? (
    <ProjectCommitsView
      spaceId={spaceId}
      key={checkout}
      checkout={checkout}
      repoLabel={repoLabel}
      branchLabel={branchLabel}
      webUrl={webUrl}
    />
  ) : null;
}
