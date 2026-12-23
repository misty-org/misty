import { Refused } from "@misty/work/host/refused";
import { resolveBlocks } from "@misty/ui/review";
import { forgeKindFromUrl } from "@misty/work/git/forge_words";
import type {
  ChangedPath,
  DiffSource,
  RepositoryRequests,
} from "@misty/work/git/repository_requests";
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
  "git.changes": async (owner, { workspace, scope }) => {
    const folder = await folderOf(owner, workspace);
    const status = await repositoryForgeAPI.status(folder);
    const { base, forge } = await remoteOf(folder);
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
  "pulls.get": async (owner, { workspace, number, filter }) => {
    const pulls = await repositoryForgeAPI.pullRequests(await folderOf(owner, workspace), filter);
    const pull = pulls.find((item) => item.number === number);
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
};
