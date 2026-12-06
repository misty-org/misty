import { useEffect, useRef, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  FieldError,
  Input,
  ListRow,
  notify,
  OptionSelect,
  PaneLoading,
  RowGroupSection,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { useUserStore } from "@/features/account/core";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { branchSlugFromEngine } from "./branch_name";
import { useChatBranches, type ChatBranchMode } from "./chat_branch";

interface BranchView {
  name: string;
  mine: boolean;
}

interface RepoView {
  path: string;
  branches: BranchView[];
}

const NEW = "";
const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function PickBranch(props: {
  projectId: string;
  conversationId: string;
  words: string;
  onDone(): void;
}) {
  const username = useUserStore((state) => state.me?.username ?? "");
  const [repo, setRepo] = useState<RepoView | null | undefined>(undefined);
  const [picked, setPicked] = useState(NEW);
  const [name, setName] = useState("");
  const [mode, setMode] = useState<ChatBranchMode>("worktree");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [missing, setMissing] = useState<string[]>([]);
  const [fixing, setFixing] = useState(false);
  const named = useRef(false);
  const naming = useRef<AbortController | null>(null);

  const suggest = (proposed: string | null) =>
    invoke<string>("project_branch_suggest", {
      projectId: props.projectId,
      words: props.words,
      proposed,
    });

  const nameByAgent = async () => {
    naming.current?.abort();
    const controller = new AbortController();
    naming.current = controller;
    const slug = await branchSlugFromEngine(props.words, controller.signal);
    if (!slug || controller.signal.aborted || named.current) return;
    const proposed = await suggest(slug).catch(() => null);
    if (proposed && !controller.signal.aborted && !named.current) setName(proposed);
  };

  const open = async (parent?: string) => {
    setError("");
    try {
      const found = await invoke<RepoView | null>("project_repo_open", {
        projectId: props.projectId,
        parent: parent ?? null,
        name: null,
      });
      setRepo(found);
      if (!found) return;
      named.current = false;
      setName(await suggest(null));
      void nameByAgent();
      setMissing(
        await invoke<string[]>("project_gitignore_check", { projectId: props.projectId }).catch(
          () => [],
        ),
      );
    } catch (reason) {
      setRepo(null);
      setError(message(reason));
    }
  };

  const opening = useRef(open);
  useEffect(() => {
    opening.current = open;
  });

  useEffect(() => {
    void opening.current();
    return () => naming.current?.abort();
  }, [props.projectId]);

  const fixGitignore = async () => {
    setFixing(true);
    setError("");
    try {
      const branch = await invoke<string>("project_gitignore_fix", {
        projectId: props.projectId,
      });
      setMissing([]);
      setRepo((current) =>
        current
          ? { ...current, branches: [...current.branches, { name: branch, mine: true }] }
          : current,
      );
      notify({ message: `Made ${branch} with the missing .gitignore lines` });
    } catch (reason) {
      setError(message(reason));
    } finally {
      setFixing(false);
    }
  };

  const pickFolder = async () => {
    const parent = await invoke<string | null>("project_parent_pick", {
      account: agentAccountId(),
    });
    if (parent) {
      setRepo(undefined);
      await open(parent);
    }
  };

  const startChat = async () => {
    setBusy(true);
    setError("");
    try {
      await useChatBranches.getState().choose(props.conversationId, {
        projectId: props.projectId,
        branch: picked || name.trim(),
        mode,
        existing: Boolean(picked),
      });
      props.onDone();
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };

  if (repo === undefined) return <PaneLoading inline label="Opening the Project" />;
  if (repo === null)
    return (
      <div className="grid gap-2">
        <EmptyState
          inline
          title="No clone on this computer"
          action={{ label: "Choose a folder", onClick: () => void pickFolder() }}
        />
        <FieldError message={error} />
      </div>
    );
  const mine = repo.branches.filter((branch) => branch.mine);
  return (
    <>
      <DialogBody className="grid gap-4">
        {mine.length ? (
          <Field label="Branch">
            <OptionSelect
              value={picked}
              onValueChange={setPicked}
              options={[
                { value: NEW, label: "A new branch" },
                ...mine.map((branch) => ({ value: branch.name, label: branch.name })),
              ]}
            />
          </Field>
        ) : null}
        {picked === NEW ? (
          <Field label="New branch">
            <Input
              value={name}
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => {
                named.current = true;
                setName(event.target.value);
              }}
            />
          </Field>
        ) : null}
        {missing.length ? (
          <RowGroupSection
            title="Missing from .gitignore"
            action={{
              label: "Make a fix branch",
              onSelect: () => void fixGitignore(),
              disabled: fixing || !username,
            }}
          >
            {missing.map((line) => (
              <ListRow key={line} label={line} />
            ))}
          </RowGroupSection>
        ) : null}
        <ChoiceGroup
          label="Where the chat works"
          value={mode}
          onChange={setMode}
          fill
          options={[
            { value: "worktree" as ChatBranchMode, label: "Its own worktree" },
            { value: "direct" as ChatBranchMode, label: "In the clone" },
          ]}
        />
        <FieldError message={error} />
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={props.onDone}>
          Cancel
        </Button>
        <Button
          variant="primary"
          disabled={
            busy || !username || (picked === NEW && !name.trim().startsWith(`${username}/`))
          }
          onClick={() => void startChat()}
        >
          Start
        </Button>
      </DialogFooter>
    </>
  );
}

export function ChatBranchPicker(props: {
  projectId: string;
  conversationId: string;
  words?: string;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button size="sm" variant="secondary" onClick={() => setOpen(true)}>
        Pick a branch
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Branch for this chat</DialogTitle>
          </DialogHeader>
          {open ? (
            <PickBranch
              projectId={props.projectId}
              conversationId={props.conversationId}
              words={props.words ?? ""}
              onDone={() => setOpen(false)}
            />
          ) : null}
        </DialogContent>
      </Dialog>
    </>
  );
}
