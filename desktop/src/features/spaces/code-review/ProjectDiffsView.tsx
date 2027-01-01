import { useEffect, useState } from "react";
import {
  CommitPushNotice,
  Button,
  ErrorState,
  PaneLoading,
  Pressable,
  WorkingTreeFiles,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  notify,
} from "@misty-ui/desktop";
import { noChangesLine, type WorkingTreeArea } from "@misty/core/git/workingTree";
import { FileNameIcon } from "@features/files/access";
import {
  hasPendingChatEditsIn,
  repositoryForgeAPI,
  type WorkingDiffScope,
} from "@features/agents/projectRepository";
import { useAskedChanges } from "@shared/lib/askedChanges";
import { ProjectCommitsView } from "./ProjectCommitsView";
import { useCheckoutGit } from "./useCheckoutGit";
import { useSubmodules } from "./useSubmodules";
import { useWorkingTree } from "./useWorkingTree";
import { WorkingTreePatches } from "./WorkingTreePatches";
import { WorkingTreeConflict, type ReadConflictFile } from "./WorkingTreeConflict";
import { ResolveWorkspaceConflict } from "./ResolveWorkspaceConflict";
import { CommitBox } from "./CommitBox";
import { SubmodulePicker } from "./SubmodulePicker";
import { SourceDraftAction } from "./SourceDraftAction";
import { CheckoutToolbar } from "./CheckoutToolbar";

const areas: WorkingTreeArea[] = ["conflicts", "unstaged", "staged", "untracked", "base"];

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
  spaceId,
  workspaceAccount,
  readConflictFile,
  hasPendingEdits,
  stacked = false,
  conversationId,
}: {
  checkout: string;
  repoLabel: string;
  defaultBranch: string;
  spaceId?: string;
  workspaceAccount?: string;
  readConflictFile?: ReadConflictFile;
  hasPendingEdits?(): boolean;
  /** The changes over their files, for a narrow panel. */
  stacked?: boolean;
  /** The chat that made these changes, which review comments are sent to. */
  conversationId?: string;
}) {
  const [panel, setPanel] = useState<"history">();
  const [scope, setScope] = useState<WorkingDiffScope>("all");
  const [tree, setTree] = useState(false);
  const [query, setQuery] = useState("");
  const { submodules, activeSubmodule, setActiveSubmodule } = useSubmodules(checkout);
  const selectedSubmoduleObj = submodules.find((s) => s.path === activeSubmodule);
  const effectiveCheckout = selectedSubmoduleObj?.absPath ?? checkout;
  const effectiveRepoLabel = selectedSubmoduleObj
    ? `${repoLabel} / ${selectedSubmoduleObj.path}`
    : repoLabel;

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
  } = useWorkingTree(effectiveCheckout, scope, defaultBranch, query);
  const {
    busy,
    runGit,
    commit,
    commitMessage,
    setCommitMessage,
    canPrepareCommit,
    canCommit,
    handleCommit,
    pushBranch,
    pushError,
    setPushError,
    stage,
    discardFile,
    dialog,
  } = useCheckoutGit({
    checkout: effectiveCheckout,
    parentCheckout: checkout,
    status,
    scope,
    query,
    loading,
    hasConflicts,
  });

  const asked = useAskedChanges((state) => state.byChat[conversationId ?? ""]);
  useEffect(() => {
    if (!asked || !conversationId || !status || loading) return;
    if (query || filtered) {
      setQuery("");
      return;
    }
    // What is on screen can be older than the file's change. A read that starts now stops this, and ends in it again.
    const ready = setTimeout(() => {
      useAskedChanges.getState().shown(conversationId);
      setPanel(undefined);
      const { path } = asked;
      const area = path && areas.find((one) => group(one).entries.some((e) => e.path === path));
      select(path && area ? { area, path } : null);
    }, 0);
    return () => clearTimeout(ready);
  }, [asked, conversationId, filtered, group, loading, query, select, status]);

  const common = {
    tree,
    busy: busy || loading,
    filtered,
    renderIcon: (name: string, kind: "file" | "folder", open?: boolean) => (
      <FileNameIcon name={name} kind={kind} open={open} />
    ),
  };
  const [resolving, setResolving] = useState<string>();
  const canSwitch = () => {
    if (!hasPendingEdits?.() && !hasPendingChatEditsIn(effectiveCheckout)) return true;
    notify({ message: "Save or discard open editor changes before switching branches." });
    return false;
  };
  if (panel === "history")
    return (
      <ProjectCommitsView
        spaceId={spaceId}
        checkout={effectiveCheckout}
        repoLabel={effectiveRepoLabel}
        branchLabel={status?.branch || defaultBranch}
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
      checkout={effectiveCheckout}
      spaceId={spaceId}
      branch={status?.branch || defaultBranch}
      repoLabel={effectiveRepoLabel}
      defaultBranch={defaultBranch}
      scope={scope}
      account={workspaceAccount}
      conversationId={conversationId}
    />
  );
  const fileColumn = (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      <CheckoutToolbar
        checkout={effectiveCheckout}
        account={workspaceAccount}
        spaceId={spaceId}
        status={status}
        loading={loading}
        defaultBranch={defaultBranch}
        onSwitch={(change) => {
          if (!workspaceAccount || !canSwitch()) return;
          void runGit(
            async () => {
              await repositoryForgeAPI.switchBranch(effectiveCheckout, workspaceAccount, change);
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
        onHistory={() => setPanel("history")}
        onPull={() =>
          void runGit(() => repositoryForgeAPI.pull(effectiveCheckout), "Pulled latest changes.")
        }
        onPush={() => void pushBranch()}
        onRefresh={() => void load()}
      />

      {submodules.length > 0 ? (
        <SubmodulePicker
          repoLabel={repoLabel}
          submodules={submodules}
          value={activeSubmodule}
          onChange={(next) => {
            setActiveSubmodule(next);
            setPushError(undefined);
            select(null);
          }}
        />
      ) : null}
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
              {noChangesLine(scope, defaultBranch, { tooLarge, filtered })}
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
                className="self-center"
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

      <CommitBox
        commit={commit}
        message={commitMessage}
        onMessage={setCommitMessage}
        busy={busy}
        canCommit={canCommit}
        onCommit={(push) => void handleCommit(push)}
        onShowConflicts={
          hasConflicts && (scope === "base" || !conflicts.length)
            ? () => {
                setScope("all");
                setQuery("");
                select(null);
              }
            : undefined
        }
        draft={
          spaceId ? (
            <SourceDraftAction
              spaceId={spaceId}
              checkout={effectiveCheckout}
              repoLabel={effectiveRepoLabel}
              branch={status?.branch || defaultBranch}
              context={{ kind: "commit", staged: commit.selection === "staged" }}
              disabled={!canPrepareCommit}
            />
          ) : null
        }
      />
    </div>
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
          {fileColumn}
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
              checkout={effectiveCheckout}
              account={workspaceAccount}
              onResolve={workspaceAccount ? setResolving : undefined}
              readFile={readConflictFile}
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
          checkout={effectiveCheckout}
          path={resolving}
          hasPendingEdits={hasPendingEdits}
          onClose={() => setResolving(undefined)}
        />
      )}
    </section>
  );
}
