import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  SearchablePicker,
} from "@misty-ui/desktop";
import { fetchBranch, linkPull, pullChoices, type PullChoice } from "@misty/work/build/fixes";
import {
  createBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import type { LocalRepositoryEntry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import {
  addRepoWorktree,
  failureText,
  listWorktrees,
} from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { tellFailure } from "./useReview";

/** Opens a branch in a folder of its own, or finds where it is open already. */
async function checkoutOf(account: string, repo: string, branch: string) {
  const open = (await listWorktrees(account, repo)).find(
    (tree) => !tree.prunable && tree.branch?.replace(/^refs\/heads\//, "") === branch,
  );
  if (open) return { path: open.main ? repo : open.path, main: open.main };
  await fetchBranch({ checkout: repo, branch });
  const made = await addRepoWorktree(account, repo, branch, { newBranch: false });
  return { path: made.path, main: false };
}

/** Starts a chat on the branch of a pull request, or on any other branch. Only for a folder on this computer. */
export function StartFromPullRequestDialog({
  open,
  account,
  scope,
  repo,
  onClose,
  onStarted,
}: {
  open: boolean;
  account: string;
  scope: string;
  repo: LocalRepositoryEntry;
  onClose(): void;
  onStarted(thread: BuildThread): void;
}) {
  const [pulls, setPulls] = useState<PullChoice[]>();
  const [number, setNumber] = useState("");
  const [branch, setBranch] = useState("");
  const [problem, setProblem] = useState("");
  const [unread, setUnread] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setPulls(undefined);
    setNumber("");
    setBranch("");
    setProblem("");
    setUnread("");
    void pullChoices({ checkout: repo.path })
      .then((found) => alive && setPulls(found.pulls))
      .catch((error: unknown) => {
        if (!alive) return;
        // A branch can still be typed.
        setPulls([]);
        setUnread(failureText(error));
      });
    return () => {
      alive = false;
    };
  }, [open, repo.path]);

  const pull = pulls?.find((choice) => String(choice.number) === number);
  const wanted = pull?.head ?? branch.trim();
  const start = async () => {
    if (!wanted || busy) return;
    setBusy(true);
    setProblem("");
    try {
      const place = await checkoutOf(account, repo.path, wanted);
      const created = createBuildThread(scope, {
        folderId: repo.id,
        folderPath: repo.path,
        checkoutPath: place.path,
        worktreeMode: place.main ? "local" : "existing_worktree",
        worktreeBranch: place.main ? undefined : wanted,
        title: pull?.title,
      });
      // The chat is there either way. Its pull request can still be linked from the chat.
      if (pull)
        await linkPull({
          conversation: created.id,
          checkout: place.path,
          number: pull.number,
        }).catch(tellFailure);
      onStarted(created);
      onClose();
    } catch (error) {
      setProblem(failureText(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>New thread from a pull request</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <Field label="Pull request" error={unread || undefined}>
            <SearchablePicker
              variant="field"
              label="Pull request"
              placeholder="Choose a pull request"
              searchLabel="Search pull requests"
              emptyLabel="No open pull requests match"
              value={number}
              disabled={busy}
              options={pulls?.map((choice) => ({
                value: String(choice.number),
                label: `#${choice.number} ${choice.title}`,
                detail: choice.head,
                keywords: [choice.head, choice.author],
              }))}
              onPick={(next) => {
                setNumber(next);
                setBranch("");
                setProblem("");
              }}
            />
          </Field>
          <Field label="Or a branch">
            <Input
              value={branch}
              placeholder="fix/sign-in"
              spellCheck={false}
              autoCapitalize="off"
              disabled={busy}
              onChange={(event) => {
                setBranch(event.target.value);
                setNumber("");
                setProblem("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) void start();
              }}
            />
          </Field>
          {problem ? <FieldError message={problem} /> : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={busy || !wanted} onClick={() => void start()}>
            Start thread
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
