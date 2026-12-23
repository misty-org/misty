import { lazy } from "react";
import { ToolSuspense, type CommitGraphEntry } from "@misty/ui";
import type { ProjectAccessClient } from "./project_access";

const EditorDiffTabInner = lazy(() => import("./EditorDiffTabInner"));

export type EditorReviewTab =
  | { id: string; kind: "commit"; sha: string; label: string }
  | { id: string; kind: "file"; path: string; staged: boolean; label: string };

/**
 * Center diff tab rendering either a full Git commit or a single changed file using `@misty/ui`'s
 * Pierre `DiffView`. Lazy-loaded so `@pierre/diffs` stays outside the startup bundle.
 */
export function EditorDiffTab(props: {
  tab: EditorReviewTab;
  access: ProjectAccessClient;
  knownCommitShas?: ReadonlySet<string>;
  onSelectCommit(sha: string): void;
  onOpenFile(path: string): void;
  onExplainCommit?(commit: CommitGraphEntry): void;
}) {
  return (
    <ToolSuspense label="Open diff" what="this diff">
      <EditorDiffTabInner {...props} />
    </ToolSuspense>
  );
}
