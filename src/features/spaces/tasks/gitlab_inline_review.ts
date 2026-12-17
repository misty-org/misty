// Orca 298e0587 mr-file-diffs.ts, mr-discussion-notes.ts and
// use-gitlab-review-actions.ts. MIT © 2026 Lovecast Inc. See NOTICE.
import type { PRLineDraft } from "@misty/ui";
import { repositoryForgeAPI, type GitPatchDiff } from "@/features/agents/project_repository";
import type { pullRequestScope } from "./pull_request_scope";
export type GitLabScope = NonNullable<ReturnType<typeof pullRequestScope>>;

export function pageNumber(cursor: string | null) {
  if (cursor === null) return 1;
  if (!/^(?:[2-9]|[1-9][0-9]|100)$/.test(cursor)) throw Error("Refresh the GitLab review.");
  return Number(cursor);
}

export async function readGitLab(scope: GitLabScope, cursor: string | null) {
  scope.verify();
  const page = pageNumber(cursor);
  const result = await repositoryForgeAPI.gitlabDiscussions(scope.target, page);
  scope.verify();
  if (
    !Array.isArray(result.threads) ||
    result.threads.length > 50 ||
    (result.next !== null && pageNumber(result.next) !== page + 1) ||
    result.threads.some(
      (row) =>
        !row ||
        !/^[a-f0-9]{40}$/i.test(row.id) ||
        !/^[a-f0-9]{64}$/i.test(row.revision) ||
        !Array.isArray(row.comments) ||
        !row.comments[0]?.id ||
        row.comments.some(
          (c) =>
            !c?.id || !/^[1-9][0-9]*$/.test(c.id) || c.url !== scope.target.url + "#note_" + c.id,
        ),
    )
  )
    throw Error("Refresh the GitLab review.");
  return result;
}

export type GitLabSnapshot = NonNullable<Awaited<ReturnType<typeof readGitLabFiles>>>;
const changed = "The GitLab diff changed. Refresh the merge request before commenting.";

// Compare the actual provider hunks with the displayed glab diff. File paths
// alone cannot identify a review position when the base branch advances.
function hunks(patch: string) {
  const first = patch.search(/^@@ /m);
  return first === -1 ? "" : patch.slice(first).replace(/\n+$/, "");
}

export function formatMultilineCommentBody(
  body: string,
  startLine: number | undefined,
  line: number,
): string {
  if (startLine === undefined || startLine === line) return body;
  if (!Number.isInteger(startLine) || startLine <= 0 || startLine > line) {
    throw Error("Choose a valid line range on the GitLab diff.");
  }
  return `Lines ${startLine}-${line}\n\n${body}`;
}

export async function readGitLabFiles(
  scope: GitLabScope,
  diff: GitPatchDiff,
  active: () => boolean,
) {
  const visible = new Map(diff.files.map((f) => [f.path, f]));
  if (visible.size !== diff.files.length) throw Error(changed);
  const files = new Map<string, boolean>();
  const cursors = new Map<string, string>();
  const revisions = new Map<string, string>();
  let snapshot: string | undefined;
  for (let page = 1; ; page++) {
    if (page > 100) throw Error(changed);
    scope.verify();
    const result = await repositoryForgeAPI.gitlabReviewFiles(scope.target, page);
    if (!active()) return;
    scope.verify();
    snapshot ??= result.revision;
    if (
      !/^[a-f0-9]{64}$/i.test(snapshot) ||
      snapshot !== result.revision ||
      result.files.length > 50
    )
      throw Error(changed);
    for (const row of result.files) {
      const displayed = visible.get(row.path);
      if (
        !displayed ||
        files.has(row.path) ||
        !/^[a-f0-9]{64}$/i.test(row.revision) ||
        (displayed.previousPath && displayed.previousPath !== row.oldPath) ||
        !hunks(row.patch) ||
        hunks(row.patch) !== hunks(displayed.patch)
      )
        throw Error(changed);
      cursors.set(row.path, String(page));
      revisions.set(row.path, row.revision);
      files.set(row.path, false);
    }
    if (!result.more) break;
  }
  function target(path: string) {
    const page = Number(cursors.get(path));
    const revision = revisions.get(path);
    if (!page || !revision || !active()) throw Error(changed);
    scope.verify();
    return { page, revision };
  }
  return {
    gitlab: true as const,
    files,
    cursors,
    async verify(path: string) {
      const { page, revision } = target(path);
      const latest = await repositoryForgeAPI.gitlabReviewFiles(scope.target, page);
      if (
        !active() ||
        latest.revision !== snapshot ||
        !latest.files.some((file) => file.path === path && file.revision === revision)
      )
        throw Error(changed);
      scope.verify();
    },
    async post({ path, body, left, line, startLine }: PRLineDraft) {
      const formattedBody = formatMultilineCommentBody(body, startLine, line);
      const { page, revision } = target(path);
      const result = await repositoryForgeAPI.gitlabLineComment(scope.target, page, {
        path,
        body: formattedBody,
        left,
        line,
        revision,
      });
      scope.verify();
      return result;
    },
    async postBatch(drafts: readonly PRLineDraft[]) {
      const uniquePaths = [...new Set(drafts.map((d) => d.path))];
      for (const path of uniquePaths) {
        const { page, revision } = target(path);
        const latest = await repositoryForgeAPI.gitlabReviewFiles(scope.target, page);
        if (
          !active() ||
          latest.revision !== snapshot ||
          !latest.files.some((file) => file.path === path && file.revision === revision)
        ) {
          throw Error(changed);
        }
        scope.verify();
      }
      const posted: Array<{ draft: PRLineDraft; id: string; threadId: string }> = [];
      const failed: Array<{ draft: PRLineDraft; error: string }> = [];
      for (const draft of drafts) {
        try {
          const formattedBody = formatMultilineCommentBody(draft.body, draft.startLine, draft.line);
          const { page, revision } = target(draft.path);
          const result = await repositoryForgeAPI.gitlabLineComment(scope.target, page, {
            path: draft.path,
            body: formattedBody,
            left: draft.left,
            line: draft.line,
            revision,
          });
          scope.verify();
          posted.push({ draft, ...result });
        } catch (cause) {
          failed.push({
            draft,
            error: cause instanceof Error ? cause.message : "Failed to post GitLab comment.",
          });
        }
      }
      return { posted, failed };
    },
  };
}
