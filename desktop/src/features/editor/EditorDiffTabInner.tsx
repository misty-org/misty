import { useCallback, useEffect, useRef, useState } from "react";
import {
  Button,
  DiffView,
  EmptyState,
  ErrorState,
  GitCommitDetails,
  PaneLoading,
  Separator,
  Text,
  diffFilesFromPatch,
  type CommitGraphEntry,
} from "@misty/ui";
import { relativeTime } from "@misty/work/git/forge_words";
import { useCheckoutUpdates, useLiveCheckout } from "@/shared/lib/checkout_updates";
import type { EditorReviewTab } from "./EditorDiffTab";
import { checkoutOf } from "@misty/work/project/git_actions";
import type {
  ProjectAccessClient,
  ProjectGitCommitDetail,
  ProjectGitFileDiffDetail,
} from "./project_access";

/** The path from the opened folder. Nothing when the file sits outside it. */
function insideFolder(path: string, prefix: string) {
  return path.startsWith(prefix) ? path.slice(prefix.length) : undefined;
}

export default function EditorDiffTabInner({
  tab,
  access,
  knownCommitShas,
  onSelectCommit,
  onOpenFile,
  onExplainCommit,
}: {
  tab: EditorReviewTab;
  access: ProjectAccessClient;
  knownCommitShas?: ReadonlySet<string>;
  onSelectCommit(sha: string): void;
  onOpenFile(path: string): void;
  onExplainCommit?(commit: CommitGraphEntry): void;
}) {
  const [commit, setCommit] = useState<ProjectGitCommitDetail | null>(null);
  const [fileDiff, setFileDiff] = useState<ProjectGitFileDiffDetail | null>(null);
  const [parentNumber, setParentNumber] = useState<number>(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    setParentNumber(1);
  }, [tab.id]);

  // A commit never changes, but a file's diff does.
  const readAgain = useCallback(() => {
    if (tab.kind === "file") setReloadKey((value) => value + 1);
  }, [tab.kind]);
  useCheckoutUpdates(checkoutOf(access), readAgain);
  useLiveCheckout(checkoutOf(access), readAgain);

  const shown = useRef("");
  useEffect(() => {
    let cancelled = false;
    // Keep the diff on screen while it reads again, so the page doesn't jump.
    const key = `${tab.id}:${parentNumber}`;
    if (shown.current !== key) setLoading(true);
    setError(null);
    const run = async () => {
      if (tab.kind === "commit") {
        const detail = await access.gitCommitDetails(
          tab.sha,
          parentNumber > 1 ? parentNumber : null,
        );
        if (!cancelled) {
          setCommit(detail);
          setFileDiff(null);
        }
      } else {
        const diff = await access.gitFileDiff(tab.path, tab.staged);
        if (!cancelled) {
          setFileDiff(diff);
          setCommit(null);
        }
      }
    };
    void run()
      .catch((err: unknown) => {
        if (!cancelled) setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (cancelled) return;
        shown.current = key;
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [access, parentNumber, reloadKey, tab]);

  const openFile = (path: string, prefix: string) => {
    const relative = insideFolder(path, prefix);
    return relative ? (
      <Button size="sm" variant="quiet" onClick={() => onOpenFile(relative)}>
        Open file
      </Button>
    ) : undefined;
  };

  if (loading) return <PaneLoading label="Read diff" />;
  if (error) {
    return (
      <ErrorState
        title="Couldn’t load diff"
        line={error}
        action={{ label: "Try again", onClick: () => setReloadKey((v) => v + 1) }}
      />
    );
  }

  if (tab.kind === "commit" && commit) {
    const graphEntry: CommitGraphEntry = {
      sha: commit.sha,
      shortSha: commit.shortSha,
      subject: commit.subject,
      author: commit.author,
      dateIso: commit.dateIso,
      parentIds: commit.parentIds,
      decorations: commit.decorations,
      body: commit.body,
    };
    const patches = commit.patch.trim() ? diffFilesFromPatch(commit.patch) : [];
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <div className="flex shrink-0 flex-col gap-1 px-3 pt-3 pb-2">
          <Text size="control" weight="semibold" tone="bright" full>
            {commit.subject}
          </Text>
          <Text size="meta" tone="muted">
            {commit.author}, {relativeTime(commit.dateIso)}
          </Text>
        </div>
        <GitCommitDetails
          commit={graphEntry}
          parentLoaded={(sha) => knownCommitShas?.has(sha) ?? true}
          onParent={onSelectCommit}
          comparison={
            commit.parentIds.length > 1 ? { parentNumber, onChange: setParentNumber } : undefined
          }
          actions={
            onExplainCommit
              ? {
                  onExplain: () => onExplainCommit(graphEntry),
                }
              : undefined
          }
        />
        <Separator />
        <div className="misty-scrollbar flex min-h-0 flex-1 flex-col overflow-auto">
          {patches.length > 0 ? (
            patches.map((filePatch) => (
              <DiffView
                key={filePatch.path}
                input={{ patch: commit.patch, path: filePatch.path }}
                headerActions={openFile(filePatch.path, commit.prefix)}
              />
            ))
          ) : (
            <EmptyState title="No file changes in this commit" />
          )}
        </div>
      </div>
    );
  }

  if (tab.kind === "file" && fileDiff) {
    const hasContent = fileDiff.before !== null || fileDiff.after !== null || fileDiff.patch.trim();
    return (
      <div className="misty-scrollbar flex min-h-0 min-w-0 flex-1 flex-col overflow-auto">
        {hasContent ? (
          <DiffView
            input={
              fileDiff.before !== null || fileDiff.after !== null
                ? { path: fileDiff.path, before: fileDiff.before, after: fileDiff.after }
                : { patch: fileDiff.patch, path: fileDiff.path }
            }
            headerActions={openFile(fileDiff.path, fileDiff.prefix)}
          />
        ) : (
          <EmptyState title="No changes left in this file" />
        )}
      </div>
    );
  }

  return <EmptyState title="No diff available" />;
}
