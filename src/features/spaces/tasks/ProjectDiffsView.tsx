import { Upload } from "lucide-react";
import { useState } from "react";
import {
  CommitPushNotice,
  Button,
  ErrorState,
  IconButton,
  PaneLoading,
  OverflowFadeText,
  Pressable,
  WorkingTreeFiles,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  Textarea,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { checkoutChanged, committedBeforePushFailed } from "@/shared/lib/checkout_updates";
import { FileNameIcon } from "@/features/files";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  hasPendingChatEditsIn,
  repositoryForgeAPI,
  type WorkingDiffScope,
} from "@/features/agents/project_repository";
import { ProjectCommitsView } from "./ProjectCommitsView";
import { useWorkingTree } from "./use_working_tree";
import { WorkingTreePatches } from "./WorkingTreePatches";
import { WorkingTreeConflict, type ReadConflictFile } from "./WorkingTreeConflict";
import { ResolveWorkspaceConflict } from "./ResolveWorkspaceConflict";
import { formatForgeError } from "./ForgeVisuals";
import { SourceDraftAction } from "./SourceDraftAction";
import type { SpaceProject } from "./task_types";
import { CheckoutToolbar } from "./CheckoutToolbar";
import { spaceTasksPath } from "./tasks_route";

export function ProjectDiffsView(props: Parameters<typeof CheckoutChanges>[0]) {
  return (
    <CheckoutChanges
      key={JSON.stringify([props.workspaceAccount, props.spaceId, props.checkout])}
      {...props}
    />
  );
}

function CheckoutChanges({
  checkout,
  repoLabel,
  defaultBranch,
  webUrl,
  spaceId,
  workspaceReview,
  trackerProject,
  workspaceAccount,
  readConflictFile,
  hasPendingEdits,
  stacked = false,
}: {
  checkout: string;
  repoLabel: string;
  defaultBranch: string;
  webUrl: string | null;
  spaceId?: string;
  workspaceReview?: boolean;
  trackerProject?: SpaceProject;
  workspaceAccount?: string;
  readConflictFile?: ReadConflictFile;
  hasPendingEdits?(): boolean;
  /** The changes over their files, for a narrow panel. */
  stacked?: boolean;
}) {
  const [panel, setPanel] = useState<"history">();
  const [scope, setScope] = useState<WorkingDiffScope>("all");
  const [tree, setTree] = useState(false);
  const [query, setQuery] = useState("");
  const {
    status,
    diff,
    loading,
    error,
    load,
    select,
    selection,
    group,
    shownFiles,
    count,
    filtered,
    tooLarge,
    hasConflicts,
    conflicts,
    skipped,
    unstaged,
    untracked,
  } = useWorkingTree(checkout, scope, defaultBranch, query);
  const [commitMessage, setCommitMessage] = useState("");
  const [pushError, setPushError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  const runGit = async (work: () => Promise<unknown>, successMessage: string) => {
    if (busy) return;
    setBusy(true);
    try {
      await work();
      notify({ message: successMessage });
      checkoutChanged(checkout);
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Git operation failed."),
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const pushBranch = () =>
    runGit(async () => {
      await repositoryForgeAPI.push(checkout);
      setPushError(undefined);
    }, "Pushed branch.");
  const stagedCount = status?.staged.length ?? 0;
  const commitAll = !stagedCount;
  const canPrepareCommit =
    !!status &&
    !loading &&
    !busy &&
    (stagedCount > 0 ||
      (!query.trim() &&
        status.unstaged.length + status.untracked.length > 0 &&
        scope !== "base" &&
        scope !== "staged"));
  const canCommit = !hasConflicts && canPrepareCommit && !!commitMessage.trim();
  const handleCommit = async (push: boolean) => {
    if (!canCommit) return;
    setBusy(true);
    try {
      await repositoryForgeAPI.commitAndPush(
        checkout,
        commitMessage.trim(),
        push,
        commitAll ? "all" : "staged",
      );
      setCommitMessage("");
      notify({ message: push ? "Committed and pushed." : "Committed changes." });
      if (push) setPushError(undefined);
    } catch (cause) {
      const detail = committedBeforePushFailed(cause);
      if (detail) {
        setCommitMessage("");
        setPushError(detail);
      } else {
        notify({ message: formatForgeError(cause, "Commit failed."), tone: "error" });
      }
    } finally {
      // A failed hook may have left the staged set changed as well.
      checkoutChanged(checkout);
      setBusy(false);
    }
  };

  const discardFile = async (path: string, untracked: boolean) => {
    const ok = await confirm({
      title: untracked ? "Delete untracked file?" : "Discard changes?",
      what: untracked
        ? `${path} will be permanently deleted.`
        : `Unstaged changes in ${path} will be discarded.`,
      confirmLabel: untracked ? "Delete" : "Discard",
    });
    if (!ok) return;
    await runGit(
      () => repositoryForgeAPI.discard(checkout, path, untracked),
      untracked ? `Deleted ${path}.` : `Discarded changes in ${path}.`,
    );
  };

  const common = {
    tree,
    busy: busy || loading,
    filtered,
    renderIcon: (name: string, kind: "file" | "folder", open?: boolean) => (
      <FileNameIcon name={name} kind={kind} open={open} />
    ),
  };
  const stage = (paths: string[], undo = false) => {
    if (!paths.length || busy || loading) return;
    const action = undo ? repositoryForgeAPI.unstage : repositoryForgeAPI.stage;
    void runGit(
      () => action(checkout, paths),
      (undo ? "Unstaged " : "Staged ") +
        (paths.length === 1 ? paths[0] : paths.length + " files") +
        ".",
    );
  };
  const [resolving, setResolving] = useState<string>();
  const canSwitch = () => {
    if (!hasPendingEdits?.() && !hasPendingChatEditsIn(checkout)) return true;
    notify({ message: "Save or discard open editor changes before switching branches." });
    return false;
  };
  const openTasksSurface = (surface: "prs" | "issues") =>
    spaceId && trackerProject
      ? () =>
          requestOpenRoute(
            spaceTasksPath(
              spaceId,
              new URLSearchParams({ project: trackerProject.id, surface }),
            ),
            false,
          )
      : undefined;
  if (workspaceReview && panel === "history")
    return (
      <ProjectCommitsView
        spaceId={spaceId}
        checkout={checkout}
        repoLabel={repoLabel}
        branchLabel={status?.branch || defaultBranch}
        webUrl={webUrl}
        onBack={() => setPanel(undefined)}
      />
    );
  const patches = (
    <WorkingTreePatches
      skipped={skipped.length}
      onReviewConflicts={() => {
        if (skipped[0]) select({ area: "conflicts", path: skipped[0].path });
      }}
      shownFiles={shownFiles}
      count={count}
      selected={selection?.path ?? null}
      filtered={filtered}
      failed={!!error}
      loading={loading && !diff}
      repoLabel={repoLabel}
      defaultBranch={defaultBranch}
      scope={scope}
    />
  );
  return (
    <section
      aria-label="Diffs"
      className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      <SplitPanes
        direction={stacked ? "vertical" : "horizontal"}
        className="min-h-0 flex-1 overflow-hidden"
      >
        <SplitPane
          defaultSize={stacked ? 45 : 30}
          minSize={22}
          maxSize={stacked ? 78 : 48}
          className="flex min-h-0 flex-col overflow-hidden"
        >
          <div className="flex h-full min-h-0 flex-col overflow-hidden">
            <CheckoutToolbar
              checkout={checkout}
              account={workspaceAccount}
              spaceId={spaceId}
              project={trackerProject}
              status={status}
              workspaceReview={workspaceReview}
              loading={loading}
              defaultBranch={defaultBranch}
              onSwitch={(change) => {
                if (!workspaceAccount || !canSwitch()) return;
                void runGit(
                  async () => {
                    await repositoryForgeAPI.switchBranch(checkout, workspaceAccount, change);
                    setPushError(undefined);
                    select(null);
                  },
                  "Switched to " + change.name + ".",
                );
              }}
              scope={scope}
              onScope={setScope}
              tree={tree}
              onTree={setTree}
              query={query}
              onQuery={setQuery}
              busy={busy}
              onHistory={workspaceReview ? () => setPanel("history") : undefined}
              onPullRequests={workspaceReview ? openTasksSurface("prs") : undefined}
              onIssues={workspaceReview ? openTasksSurface("issues") : undefined}
              onPull={() =>
                void runGit(() => repositoryForgeAPI.pull(checkout), "Pulled latest changes.")
              }
              onPush={() => void pushBranch()}
              onWeb={webUrl ? () => void openExternalLink(webUrl) : undefined}
              onRefresh={() => void load()}
            />

            {pushError && (
              <CommitPushNotice
                busy={busy}
                detail={pushError}
                onPush={() => void pushBranch()}
                onDismiss={() => setPushError(undefined)}
              />
            )}
            <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-2 py-2">
              {loading && !diff ? (
                <PaneLoading inline label="Loading changes" />
              ) : error ? (
                <ErrorState
                  title="Couldn't load changes"
                  line={error}
                  action={{ label: "Try again", onClick: () => void load() }}
                />
              ) : !count ? (
                <div className="p-3">
                  <Text size="meta" tone="muted">
                    {tooLarge
                      ? "Filter is too long. Use at most 2 KB."
                      : filtered
                        ? "No files match this filter."
                        : scope === "base"
                          ? "No commits ahead of " + (defaultBranch || "base") + "."
                          : scope === "all"
                            ? "Working tree is clean."
                            : "No " + scope + " changes."}
                  </Text>
                </div>
              ) : (
                <div className="flex flex-col gap-3">
                  <Pressable
                    wash="row"
                    selected={selection === null}
                    onClick={() => select(null)}
                    className="flex items-center gap-2 rounded-lg px-2.5 py-1.5"
                  >
                    <Text size="control" weight="medium">
                      {scope === "base" ? "All files" : "All changes"} ({count})
                    </Text>
                  </Pressable>
                  {unstaged.length > 0 && untracked.length > 0 && scope !== "base" && (
                    <Button
                      variant="quiet"
                      disabled={busy || loading}
                      onClick={() =>
                        stage([...unstaged.map((e) => e.path), ...untracked.map((e) => e.path)])
                      }
                    >
                      {filtered ? "Stage all matching files" : "Stage all"}
                    </Button>
                  )}
                  {scope === "base" ? (
                    <WorkingTreeFiles {...common} {...group("base")} />
                  ) : (
                    <>
                      <WorkingTreeFiles
                        {...common}
                        {...group("conflicts")}
                        onResolve={workspaceAccount ? setResolving : undefined}
                      />
                      <WorkingTreeFiles
                        {...common}
                        {...group("staged")}
                        onStage={(paths) => stage(paths, true)}
                      />
                      <WorkingTreeFiles
                        {...common}
                        {...group("unstaged")}
                        onStage={(paths) => stage(paths)}
                        onDiscard={(path) => void discardFile(path, false)}
                      />
                      <WorkingTreeFiles
                        {...common}
                        {...group("untracked")}
                        onStage={(paths) => stage(paths)}
                        onDiscard={(path) => void discardFile(path, true)}
                      />
                    </>
                  )}
                </div>
              )}
            </div>

            <div className="flex shrink-0 flex-col gap-2 border-t p-3">
              {hasConflicts ? (
                <>
                  <Text size="meta" tone="changed" wrap>
                    Resolve and stage all conflicts before committing.
                  </Text>
                  {(scope === "base" || !conflicts.length) && (
                    <Button
                      variant="quiet"
                      onClick={() => {
                        setScope("all");
                        setQuery("");
                        select(null);
                      }}
                    >
                      Show all conflicts
                    </Button>
                  )}
                </>
              ) : (
                commitAll &&
                query.trim() && (
                  <Text size="meta" tone="muted" wrap>
                    Stage the files you want to commit.
                  </Text>
                )
              )}
              <Textarea
                rows={2}
                aria-label="Commit message"
                placeholder="Commit message…"
                className="resize-none"
                value={commitMessage}
                disabled={busy}
                onChange={(event) => setCommitMessage(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                    event.preventDefault();
                    void handleCommit(false);
                  }
                }}
              />
              <div className="flex min-w-0 items-center gap-1.5">
                <Button
                  variant="secondary"
                  shrink
                  className="flex-1"
                  disabled={!canCommit}
                  onClick={() => void handleCommit(false)}
                >
                  <OverflowFadeText full>
                    {commitAll ? "Commit all" : "Commit staged (" + stagedCount + ")"}
                  </OverflowFadeText>
                </Button>
                {spaceId && (
                  <SourceDraftAction
                    spaceId={spaceId}
                    context={{ kind: "commit", staged: !commitAll }}
                    disabled={!canPrepareCommit}
                  />
                )}
                <IconButton
                  label={commitAll ? "Commit all and push" : "Commit staged and push"}
                  variant="primary"
                  disabled={!canCommit}
                  onClick={() => void handleCommit(true)}
                >
                  <Upload />
                </IconButton>
              </div>
            </div>
          </div>
        </SplitPane>

        <SplitHandle
          direction={stacked ? "vertical" : "horizontal"}
          seam
          label="Resize file list"
        />

        <SplitPane className="flex min-h-0 flex-col overflow-hidden">
          {selection?.area === "conflicts" && diff ? (
            <WorkingTreeConflict
              key={selection.path}
              snapshot={diff}
              path={selection.path}
              checkout={checkout}
              account={workspaceAccount}
              onResolve={workspaceAccount ? setResolving : undefined}
              readFile={workspaceReview ? readConflictFile : undefined}
              unstaged={scope === "unstaged"}
            >
              {patches}
            </WorkingTreeConflict>
          ) : (
            patches
          )}
        </SplitPane>
      </SplitPanes>
      {dialog}
      {resolving && workspaceAccount && (
        <ResolveWorkspaceConflict
          account={workspaceAccount}
          spaceId={spaceId}
          checkout={checkout}
          path={resolving}
          hasPendingEdits={hasPendingEdits}
          onClose={() => setResolving(undefined)}
        />
      )}
    </section>
  );
}
