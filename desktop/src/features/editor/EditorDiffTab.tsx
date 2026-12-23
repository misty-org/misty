import { useEffect, useState } from "react";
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
import type {
  ProjectAccessClient,
  ProjectGitCommitDetail,
  ProjectGitFileDiffDetail,
} from "./project_access";

export type EditorReviewTab =
  | { id: string; kind: "commit"; sha: string; label: string }
  | { id: string; kind: "file"; path: string; staged: boolean; label: string };

/**
 * Center diff tab rendering either a full Git commit or a single changed file using `@misty/ui`'s
 * Pierre `DiffView`.
 */
export function EditorDiffTab({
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

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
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
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [access, parentNumber, reloadKey, tab]);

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
            commit.parentIds.length > 1
              ? { parentNumber, onChange: setParentNumber }
              : undefined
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
                headerActions={
                  <Button
                    size="sm"
                    variant="quiet"
                    onClick={() => onOpenFile(filePatch.path)}
                  >
                    Open file
                  </Button>
                }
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
            headerActions={
              <Button size="sm" variant="quiet" onClick={() => onOpenFile(fileDiff.path)}>
                Open file
              </Button>
            }
          />
        ) : (
          <EmptyState title="No changes left in this file" />
        )}
      </div>
    );
  }

  return <EmptyState title="No diff available" />;
}
