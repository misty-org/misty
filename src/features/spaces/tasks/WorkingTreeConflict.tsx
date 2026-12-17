// Orca editor/conflict-review/EditorConflictReviewSurface.tsx adapted to
// Misty's granted file reads and the existing Git patch scope. MIT, see NOTICE.
// Copyright (c) 2026 Lovecast Inc.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { GitConflictReview, PaneLoading } from "@misty/ui";
import { repositoryForgeAPI, type GitPatchDiff } from "@/features/agents/project_repository";

export type ReadConflictFile = (
  owner: { account: string; root: string },
  path: string,
) => Promise<{ kind: "text" | "image" | "binary"; truncated: boolean; text: string | null }>;

interface ConflictProps {
  checkout: string;
  path: string;
  snapshot: GitPatchDiff;
  unstaged: boolean;
  account?: string;
  readFile?: ReadConflictFile;
}

type Preview = { source: "file" | "patch"; content: string; unavailable?: string };

async function inspect({
  checkout,
  path,
  snapshot,
  unstaged,
  account,
  readFile,
}: ConflictProps): Promise<Preview> {
  if (readFile) {
    // Only the approved workspace provides this capability. Never fall back
    // to a path-only read or ask for new grants when it is unavailable.
    if (!account || path.includes("\uFFFD")) throw new Error("File unavailable.");
    const file = await readFile({ account, root: checkout }, path);
    if (file.kind !== "text" || file.text == null || file.text.includes("\0"))
      return {
        source: "file",
        content: "",
        unavailable: "Binary files have no text conflicts to preview.",
      };
    if (file.truncated)
      return {
        source: "file",
        content: "",
        unavailable: "This file is too large for a complete preview.",
      };
    return { source: "file", content: file.text };
  }
  // Projects are managed checkouts. A normal unstaged diff uses Git's
  // combined format for unmerged paths. Only a two-way HEAD comparison
  // lets us reconstruct contiguous working-tree lines for this selection.
  const head = unstaged ? await repositoryForgeAPI.workingDiff(checkout, "all") : snapshot;
  const content = head.files.find((entry) => entry.path === path)?.patch ?? "";
  return { source: "patch", content };
}

export function WorkingTreeConflict({
  children,
  onResolve,
  ...props
}: ConflictProps & { children: ReactNode; onResolve?(path: string): void }) {
  const { snapshot, checkout, path, account, readFile, unstaged } = props;
  const request = useMemo(
    () => ({ checkout, path, snapshot, account, readFile, unstaged }),
    [snapshot, checkout, path, account, readFile, unstaged],
  );
  const [preview, setPreview] = useState<{ request: ConflictProps; value: Preview }>();
  useEffect(() => {
    let current = true;
    void inspect(request).then(
      (value) => {
        if (current) setPreview({ request, value });
      },
      () => {
        if (current)
          setPreview({
            request,
            value: {
              source: "file",
              content: "",
              unavailable:
                "The saved file is unavailable. Check your checkout and refresh changes.",
            },
          });
      },
    );
    return () => {
      current = false;
    };
  }, [request]);

  if (preview?.request !== request) return <PaneLoading label="Reading conflict" />;
  return (
    <GitConflictReview path={path} {...preview.value} onResolve={onResolve}>
      {children}
    </GitConflictReview>
  );
}
