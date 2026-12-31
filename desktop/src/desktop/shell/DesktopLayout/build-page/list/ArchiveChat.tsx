import { useEffect, useState } from "react";
import { create } from "zustand";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  notify,
} from "@misty-ui/desktop";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { repositoryForgeAPI } from "@/features/agents/projectRepository";
import { useSessionRegistry } from "@/features/sessions";
import {
  archiveBuildThread,
  getBuildThread,
  restoreBuildThread,
  updateBuildThread,
  useBuildThreads,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { chatHost, lookAtChat, useChatFacts } from "./chatFacts";

const useArchiving = create<{ scope: string; threads: BuildThread[] }>(() => ({
  scope: "",
  threads: [],
}));

const openPull = (id: string) => {
  const pull = useChatFacts.getState().pulls[id];
  return pull?.state === "open" || pull?.state === "draft" ? pull : undefined;
};

/** Archives chats. When one has an open pull request, its owner first says what happens to that. */
export function archiveChats(scope: string, threads: readonly BuildThread[]): void {
  const asks: BuildThread[] = [];
  for (const thread of threads) {
    if (openPull(thread.id)) asks.push(thread);
    else archiveBuildThread(scope, thread.id);
  }
  if (asks.length > 0) useArchiving.setState({ scope, threads: asks });
}

export function ArchiveChatDialog() {
  const { scope, threads } = useArchiving();
  const currentDeviceId = useCurrentDeviceId();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const single = threads.length === 1;
  const number = single && threads[0] ? openPull(threads[0].id)?.number : undefined;
  const drafts = threads.every(({ id }) => openPull(id)?.state === "draft");

  const close = () => {
    useArchiving.setState({ threads: [] });
    setError("");
  };

  const archive = async (then: "leave" | "draft" | "close") => {
    setBusy(true);
    setError("");
    try {
      for (const thread of threads) {
        const pull = openPull(thread.id);
        if (pull && then !== "leave" && !(then === "draft" && pull.state === "draft")) {
          await repositoryForgeAPI.transitionPullRequest(thread.folderPath, pull.number, then);
          const host = chatHost(thread, currentDeviceId);
          if (host !== undefined) void lookAtChat(thread.id, host);
        }
        archiveBuildThread(scope, thread.id);
        // One that fails later doesn't ask again about those that are done.
        useArchiving.setState((state) => ({
          threads: state.threads.filter((item) => item.id !== thread.id),
        }));
      }
      close();
    } catch (cause) {
      setError(failureText(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={threads.length > 0} onOpenChange={(open) => !open && !busy && close()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>
            {single ? `Archive “${threads[0]?.title}”` : `Archive ${threads.length} chats`}
          </DialogTitle>
          <DialogDescription>
            {single
              ? `Pull request${number ? ` #${number}` : ""} is still open. What should happen to it?`
              : "Their pull requests are still open. What should happen to them?"}
          </DialogDescription>
        </DialogHeader>
        {error ? (
          <DialogBody>
            <FieldError message={error} />
          </DialogBody>
        ) : null}
        <DialogFooter>
          <Button variant="danger" disabled={busy} onClick={() => void archive("close")}>
            {single ? "Close it" : "Close them"}
          </Button>
          {drafts ? null : (
            <Button variant="secondary" disabled={busy} onClick={() => void archive("draft")}>
              {single ? "Make it a draft" : "Make them drafts"}
            </Button>
          )}
          <Button variant="primary" disabled={busy} onClick={() => void archive("leave")}>
            {single ? "Leave it open" : "Leave them open"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Archives the chats that were told to go once their pull request is merged. */
export function archiveMerged(scope: string, threads: readonly BuildThread[]): void {
  const { pulls } = useChatFacts.getState();
  const { sessionsById } = useSessionRegistry.getState();
  for (const { id } of threads) {
    const thread = getBuildThread(scope, id);
    if (!thread?.archiveOnMerge || thread.archived || pulls[id]?.state !== "merged") continue;
    // It stays while it still works or asks something.
    if ((sessionsById[id]?.status ?? "idle") !== "idle") continue;
    // The choice is used up, so a chat its owner brings back stays.
    updateBuildThread(scope, id, { archived: true, archiveOnMerge: undefined });
    notify({
      message: `Archived “${thread.title}”. Its pull request was merged.`,
      action: { label: "Undo", onSelect: () => restoreBuildThread(scope, id) },
    });
  }
}

export function useArchiveMerged(scope: string): void {
  const threads = useBuildThreads(scope);
  const pulls = useChatFacts((state) => state.pulls);
  const sessions = useSessionRegistry((state) => state.sessionsById);
  useEffect(() => archiveMerged(scope, threads), [pulls, scope, sessions, threads]);
}
