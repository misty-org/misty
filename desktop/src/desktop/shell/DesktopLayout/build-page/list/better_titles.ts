import { useEffect } from "react";
import { chatPull } from "@misty/work/build/fixes";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { followBuild } from "@/native/build";
import {
  autoTitleFromPrompt,
  BUILD_TITLE_SOURCES,
  getBuildThread,
  updateBuildThread,
  useBuildThreads,
  type BuildThread,
  type BuildTitleSource,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import { useChatFacts } from "./chat_facts";

const COMMITS_READ = 30;
/** A first message this short, such as "hi" or "go on", says nothing about the work. */
const FEW_WORDS = 3;

const words = (text: string) => text.split(/\s+/).filter(Boolean).length;
const rank = (source: BuildTitleSource | undefined) =>
  source ? BUILD_TITLE_SOURCES.indexOf(source) : -1;

/** A commit's or pull request's first line as a title: without its type, its number and its full stop. */
export function titleFromSubject(subject: string): string {
  const plain = subject
    .replace(/^[a-z]+(\([^)]*\))?!?:\s*/i, "")
    .replace(/\s*\(#\d+\)\s*$/, "")
    .replace(/\.$/, "")
    .trim();
  return plain ? autoTitleFromPrompt(plain[0]!.toUpperCase() + plain.slice(1)) : "";
}

/** A title its owner gave stays, and so does one from something that says more about the work. */
const mayTake = (thread: BuildThread | undefined, source: BuildTitleSource) =>
  !!thread &&
  thread.started &&
  !thread.customTitle &&
  !thread.archived &&
  !thread.remoteOnly &&
  rank(source) > rank(thread.titleFrom);

function take(scope: string, id: string, title: string, source: BuildTitleSource): void {
  // Read again, since its owner may have named it in the meantime.
  if (!title || !mayTake(getBuildThread(scope, id), source)) return;
  updateBuildThread(scope, id, { title, titleFrom: source }, false);
}

/** The chat's own first commit says what the work became. Only a branch of its own has only its commits. */
async function commitTitle(thread: BuildThread): Promise<string> {
  if (thread.worktreeMode === "local" || thread.checkoutPath === thread.folderPath) return "";
  const commits = await repositoryForgeAPI.commits(thread.checkoutPath, COMMITS_READ);
  const author = commits[0]?.author;
  const own = commits.filter(
    (commit) =>
      commit.author === author &&
      Date.parse(commit.dateIso) >= thread.createdAt &&
      (commit.parentIds?.length ?? 1) < 2 &&
      !/^(fixup!|squash!|wip\b)/i.test(commit.subject),
  );
  return titleFromSubject(own.at(-1)?.subject ?? "");
}

/** The first message that says something, when the one the title came from doesn't. */
function messageTitle(thread: BuildThread): string {
  if (words(thread.title) > FEW_WORDS && thread.title !== "New thread") return "";
  const runs = useWorkspaceStructuredSessionStore.getState().sessions[thread.id]?.runs ?? [];
  const telling = runs.find(({ run }) => !run.by_itself && words(run.prompt) > FEW_WORDS);
  return telling ? autoTitleFromPrompt(telling.run.prompt) : "";
}

async function improve(scope: string, id: string): Promise<void> {
  const thread = getBuildThread(scope, id);
  if (!thread) return;
  if (mayTake(thread, "message")) take(scope, id, messageTitle(thread), "message");
  if (mayTake(thread, "commit")) take(scope, id, await commitTitle(thread), "commit");
}

/** Titles follow the work: a clearer message, then the chat's first commit, then its pull request. */
export function useBetterTitles(scope: string): void {
  const threads = useBuildThreads(scope);
  const pulls = useChatFacts((state) => state.pulls);

  useEffect(() => {
    let stopped = false;
    let stop: (() => void) | undefined;
    // The event also comes when a turn ends.
    void followBuild("chats", (event) => {
      if (event.type === "state" && typeof event.conversation === "string")
        void improve(scope, event.conversation).catch(() => undefined);
    })
      .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)))
      .catch(() => undefined);
    return () => {
      stopped = true;
      stop?.();
    };
  }, [scope]);

  useEffect(() => {
    for (const thread of threads) {
      if (!pulls[thread.id] || !mayTake(thread, "pull")) continue;
      void chatPull({ conversation: thread.id })
        .then(({ pull }) => take(scope, thread.id, titleFromSubject(pull?.title ?? ""), "pull"))
        .catch(() => undefined);
    }
  }, [pulls, scope, threads]);
}
