import { Refused } from "@misty/work/host/refused";
import { resolveBlocks } from "@misty/ui/review";
import { itemRemote } from "@misty/work/git/forge_items";
import { forgeKindFromUrl, formatForgeError } from "@misty/work/git/forge_words";
import type { DraftContext } from "@misty/work/git/source_drafts";
import type {
  ChangedPath,
  DiffSource,
  RepositoryRequests,
} from "@misty/work/git/repository_requests";
import { repoWebUrl } from "@misty/work/tasks/project_source";
import { spaceWindow } from "@/features/app-windows";
import { issueTemplateSource, promptForDevice } from "@/features/spaces";
import { bothSidesChanged, committedBeforePushFailed } from "@misty/work/git/working_tree";
import {
  hasPendingChatEditsIn,
  repositoryConflictAPI,
  repositoryForgeAPI,
  type GitPatchDiff,
} from "@/features/agents/project_repository";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { openWorkspace, type Owner } from "./open_workspace";

/** The longest one file's diff may be, so its answer still fits what the server passes on. */
const PATCH_LIMIT = 1_000_000;

async function folderOf({ account, scope }: Owner, workspace: string) {
  const { folder } = await openWorkspace(scope, account, workspace);
  if (!folder) throw new Refused("This workspace has no folder on that computer.");
  return folder;
}

function saved(folder: string) {
  if (hasPendingChatEditsIn(folder))
    throw new Refused("Save or discard the changes in open editors on that computer first.");
}

const withoutLines = ({ files }: GitPatchDiff): ChangedPath[] =>
  files.map(({ patch: _patch, ...file }) => file);

/** What the branch is compared with. A repository that is only on this computer has nothing. */
const remoteOf = (folder: string) =>
  repositoryForgeAPI.remoteInfo(folder).then(
    ({ url, defaultBranch }) => ({ base: defaultBranch, forge: forgeKindFromUrl(url) }),
    () => ({ base: "", forge: undefined }),
  );

async function readDiff(folder: string, source: DiffSource) {
  if (source.kind === "commit") return repositoryForgeAPI.commitDiff(folder, source.sha);
  if (source.kind === "pull") return repositoryForgeAPI.pullRequestDiff(folder, source.number);
  const { base } = await remoteOf(folder);
  return repositoryForgeAPI.workingDiff(folder, source.scope, base || undefined);
}

/** GitLab is asked with its project's address; the GitHub CLI finds the repository by the folder. */
function gitlabTarget(
  { account }: Owner,
  folder: string,
  { number, url, headSha }: { number: number; url: string; headSha: string },
) {
  const [remote, rest] = url.split("/-/merge_requests/");
  return rest ? { folder, account, remote: remote!, number, url, headSha } : undefined;
}
/** An issue or a pull request, with the address of the repository it is in. */
function itemTarget<Sha extends string | null>(
  { account }: Owner,
  folder: string,
  { number, url, headSha }: { number: number; url: string; headSha: Sha },
) {
  const remote = itemRemote(url, number);
  if (!remote) throw new Refused("Refresh this list before you change something in it.");
  return { account, folder, remote, number, url, headSha };
}
/** GitHub's templates are read, and its issues made, for the window that asks. */
async function issueSource(folder: string) {
  const { url } = await repositoryForgeAPI.remoteInfo(folder);
  const page = repoWebUrl(url);
  if (!page || forgeKindFromUrl(page) !== "github") return undefined;
  return issueTemplateSource(folder, page, spaceWindow().spaceId ?? undefined);
}
const wordsFor = (account: string, draft: DraftContext) =>
  promptForDevice(account, draft).catch((error: unknown) => {
    throw new Refused(formatForgeError(error, "Couldn’t prepare the draft."));
  });
const pageOf = (cursor: string | null) => Number(cursor) || 1;

/** Does something to a checkout, and tells the views of it that are open here. */
async function change(folder: string, work: () => Promise<unknown>) {
  try {
    await work();
  } finally {
    checkoutChanged(folder);
  }
  return {};
}

/** Answers what the owner's other devices ask about a workspace's repository. */
export const repositoryAnswers: {
  [Op in keyof RepositoryRequests]: (
    owner: Owner,
    args: RepositoryRequests[Op]["args"],
  ) => Promise<RepositoryRequests[Op]["answer"]>;
} = {
  "git.changes": async (owner, { workspace, scope, draft }) => {
    const folder = await folderOf(owner, workspace);
    const status = await repositoryForgeAPI.status(folder);
    const { base, forge } = await remoteOf(folder);
    // Only the words are wanted, so no file is read.
    if (draft)
      return { status, base, forge, files: [], prompt: await wordsFor(owner.account, draft) };
    const read = (side: typeof scope) =>
      repositoryForgeAPI.workingDiff(folder, side, base || undefined).then(withoutLines);
    const files = await read(scope);
    if (!bothSidesChanged(status, scope)) return { status, base, forge, files };
    const [staged, unstaged] = await Promise.all([read("staged"), read("unstaged")]);
    return { status, base, forge, files, staged, unstaged };
  },
  "git.diff": async (owner, { workspace, source, path }) => {
    const diff = await readDiff(await folderOf(owner, workspace), source);
    if (path === undefined) return { files: withoutLines(diff) };
    return {
      files: diff.files
        .filter((file) => file.path === path)
        .map(({ patch, ...file }) =>
          patch.length > PATCH_LIMIT ? { ...file, tooLarge: true } : { ...file, patch },
        ),
    };
  },
  "git.commits": async (owner, { workspace, limit, anchor, offset }) => ({
    commits: await repositoryForgeAPI.commits(
      await folderOf(owner, workspace),
      limit,
      anchor,
      offset,
    ),
  }),
  "git.stage": async (owner, { workspace, paths, undo }) => {
    const folder = await folderOf(owner, workspace);
    return change(folder, () =>
      undo ? repositoryForgeAPI.unstage(folder, paths) : repositoryForgeAPI.stage(folder, paths),
    );
  },
  "git.discard": async (owner, { workspace, path, untracked }) => {
    const folder = await folderOf(owner, workspace);
    return change(folder, () => repositoryForgeAPI.discard(folder, path, untracked));
  },
  "git.commit": async (owner, { workspace, message, push, selection }) => {
    const folder = await folderOf(owner, workspace);
    try {
      return await change(folder, () =>
        repositoryForgeAPI.commitAndPush(folder, message, push, selection),
      );
    } catch (error) {
      const pushError = committedBeforePushFailed(error);
      if (!pushError) throw error;
      return { pushError };
    }
  },
  "git.push": async (owner, { workspace }) => {
    const folder = await folderOf(owner, workspace);
    return change(folder, () => repositoryForgeAPI.push(folder));
  },
  "git.pull": async (owner, { workspace }) => {
    const folder = await folderOf(owner, workspace);
    saved(folder);
    return change(folder, () => repositoryForgeAPI.pull(folder));
  },
  "git.conflict": async (owner, { workspace, path }) => {
    const folder = await folderOf(owner, workspace);
    return repositoryConflictAPI.inspect({ account: owner.account, folder, path });
  },
  "git.conflict.resolve": async (owner, { workspace, path, revision, resolution, choices }) => {
    const folder = await folderOf(owner, workspace);
    saved(folder);
    const target = { account: owner.account, folder, path };
    return change(folder, async () => {
      let now = revision;
      if (choices) {
        const file = await repositoryConflictAPI.inspect(target);
        const content =
          file.revision === revision && file.text !== null && resolveBlocks(file.text, choices);
        if (typeof content !== "string")
          throw new Refused("This file changed since you opened it. Look at it again.");
        const written = await repositoryConflictAPI.change(target, now, {
          action: "save",
          content,
        });
        if (written?.text !== content)
          throw new Refused("This file changed while it was being saved. Look at it again.");
        now = written.revision;
      }
      await repositoryConflictAPI.change(target, now, { action: resolution });
    });
  },
  "git.branches": async (owner, { workspace }) =>
    repositoryForgeAPI.branches(await folderOf(owner, workspace), owner.account),
  "git.switch": async (owner, { workspace, change: to }) => {
    const folder = await folderOf(owner, workspace);
    saved(folder);
    return change(folder, () => repositoryForgeAPI.switchBranch(folder, owner.account, to));
  },
  "pulls.list": async (owner, { workspace, filter }) => {
    const pulls = await repositoryForgeAPI.pullRequests(await folderOf(owner, workspace), filter);
    return {
      pulls: pulls.map(({ body: _body, reviewComments: _comments, ...pull }) => pull),
    };
  },
  "pulls.get": async (owner, { workspace, number, filter, url }) => {
    const folder = await folderOf(owner, workspace);
    const pulls = await repositoryForgeAPI.pullRequests(folder, filter);
    const remote = url && itemRemote(url, number);
    // The list has the newest ones only. One found further down is read by itself.
    const pull =
      pulls.find((item) => item.number === number) ??
      (remote
        ? await repositoryForgeAPI.trackerPullRequest(owner.account, folder, remote, filter, {
            number,
            url,
          })
        : undefined);
    if (!pull) throw new Refused("This pull request isn’t in that list anymore.");
    return pull;
  },
  "pulls.create": async (owner, { workspace, title, body, base, draft }) => {
    const folder = await folderOf(owner, workspace);
    return change(folder, () =>
      repositoryForgeAPI.createPullRequest(folder, title, body, base, draft),
    );
  },
  "pulls.comment": async (owner, { workspace, number, body }) => {
    await repositoryForgeAPI.commentPullRequest(await folderOf(owner, workspace), number, body);
    return {};
  },
  "pulls.review": async (owner, { workspace, number, event, body }) => {
    const folder = await folderOf(owner, workspace);
    await repositoryForgeAPI.reviewPullRequest(folder, number, event, body);
    return {};
  },
  "pulls.change": async (owner, { workspace, number, change: action }) => {
    const folder = await folderOf(owner, workspace);
    await repositoryForgeAPI.transitionPullRequest(folder, number, action);
    return {};
  },
  "pulls.merge.options": async (owner, { workspace }) =>
    repositoryForgeAPI.mergeOptions(await folderOf(owner, workspace)),
  "pulls.merge": async (owner, { workspace, number, method, auto, headSha }) => {
    const folder = await folderOf(owner, workspace);
    return change(folder, () =>
      repositoryForgeAPI.mergePullRequest(folder, number, auto, method, headSha),
    );
  },
  "pulls.checkout": async (owner, { workspace, number }) => {
    const folder = await folderOf(owner, workspace);
    saved(folder);
    return change(folder, () => repositoryForgeAPI.checkoutPullRequest(folder, number));
  },
  "pulls.threads": async (owner, { workspace, cursor, ...pull }) => {
    const folder = await folderOf(owner, workspace);
    const gitlab = gitlabTarget(owner, folder, pull);
    return gitlab
      ? repositoryForgeAPI.gitlabDiscussions(gitlab, pageOf(cursor))
      : repositoryForgeAPI.reviewThreads(folder, { ...pull, cursor });
  },
  "pulls.thread": async (
    owner,
    { workspace, cursor, thread, revision, action, number, url, headSha },
  ) => {
    const folder = await folderOf(owner, workspace);
    const pull = { number, url, headSha };
    const gitlab = gitlabTarget(owner, folder, pull);
    if (!gitlab)
      await repositoryForgeAPI.reviewThreadAction(folder, { ...pull, cursor }, thread, action);
    else if (revision)
      await repositoryForgeAPI.gitlabDiscussionAction(gitlab, pageOf(cursor), {
        id: thread,
        revision,
        action,
      });
    else throw new Refused("Refresh this pull request first.");
    return {};
  },
  "pulls.reviewers": async (owner, { workspace, page, ...pull }) =>
    repositoryForgeAPI.reviewers(itemTarget(owner, await folderOf(owner, workspace), pull), page),
  "pulls.reviewer": async (owner, { workspace, change: to, ...pull }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), pull);
    await repositoryForgeAPI.changeReviewer(target, to);
    return {};
  },
  "pulls.check": async (owner, { workspace, name, checkUrl, job, ...pull }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), pull);
    return repositoryForgeAPI.checkDetails({ ...target, name, checkUrl }, job);
  },
  "pulls.check.rerun": async (owner, { workspace, name, checkUrl, job, viewer, ...pull }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), pull);
    await repositoryForgeAPI.rerunCheck({ ...target, name, checkUrl }, job, viewer);
    return {};
  },
  "issues.list": async (owner, { workspace, filter }) => {
    const issues = await repositoryForgeAPI.issues(await folderOf(owner, workspace), filter);
    return { issues: issues.map(({ body: _body, comments: _comments, ...issue }) => issue) };
  },
  "issues.get": async (owner, { workspace, number, filter, url }) => {
    const folder = await folderOf(owner, workspace);
    const issues = await repositoryForgeAPI.issues(folder, filter);
    const remote = url && itemRemote(url, number);
    const issue =
      issues.find((item) => item.number === number) ??
      (remote
        ? await repositoryForgeAPI.trackerIssue(owner.account, folder, remote, filter, {
            number,
            url,
          })
        : undefined);
    if (!issue) throw new Refused("This issue isn’t in that list anymore.");
    return issue;
  },
  "issues.templates": async (owner, { workspace }) => {
    const source = await issueSource(await folderOf(owner, workspace));
    return { offered: await source?.read() };
  },
  "issues.create": async (owner, { workspace, title, body, labels, from }) => {
    const folder = await folderOf(owner, workspace);
    if (!from) {
      await repositoryForgeAPI.createIssue(folder, title, body, labels);
      return { metadataApplied: true };
    }
    const source = await issueSource(folder);
    if (!source || (await source.read()).revision !== from.revision)
      throw new Refused("The GitHub account or templates changed. Start this issue again.");
    const { revision, template: templateKey, assignees } = from;
    return source.create({ revision, templateKey, title, body, labels, assignees });
  },
  "issues.comment": async (owner, { workspace, number, body }) => {
    await repositoryForgeAPI.commentIssue(await folderOf(owner, workspace), number, body);
    return {};
  },
  "issues.comment.change": async (owner, { workspace, change: to, ...issue }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), issue);
    await repositoryForgeAPI.changeIssueComment(target, to);
    return {};
  },
  "issues.state": async (owner, { workspace, number, state }) => {
    await repositoryForgeAPI.setIssueState(await folderOf(owner, workspace), number, state);
    return {};
  },
  "issues.reactions": async (owner, { workspace, ...issue }) =>
    repositoryForgeAPI.issueReactions(itemTarget(owner, await folderOf(owner, workspace), issue)),
  "issues.react": async (owner, { workspace, change: to, ...issue }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), issue);
    await repositoryForgeAPI.reactToIssue(target, to);
    return {};
  },
  "items.details": async (owner, { workspace, duplicate, ...item }) =>
    repositoryForgeAPI.trackerDetails(
      itemTarget(owner, await folderOf(owner, workspace), item),
      duplicate,
    ),
  "items.update": async (owner, { workspace, update, ...item }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), item);
    await repositoryForgeAPI.updateTrackerDetails(target, update);
    return {};
  },
  "items.fields": async (owner, { workspace, field, page, ...item }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), item);
    return repositoryForgeAPI.trackerFields(target, field, page);
  },
  "items.field": async (owner, { workspace, change: to, ...item }) => {
    const target = itemTarget(owner, await folderOf(owner, workspace), item);
    await repositoryForgeAPI.changeTrackerField(target, to);
    return {};
  },
};
