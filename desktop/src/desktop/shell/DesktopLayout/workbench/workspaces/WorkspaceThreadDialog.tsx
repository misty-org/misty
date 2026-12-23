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
  Input,
  OptionSelect,
  Text,
  notify,
} from "@misty/ui";
import type { WorkspaceThread } from "@/features/sessions/workspace_threads_store";
import { errorText } from "@/shared/lib/format";

export type ThreadGitMode = "main" | "new_branch" | "existing_branch";

export function WorkspaceThreadDialog({
  open,
  workspaceName,
  isGit,
  existing,
  existingBranches = [],
  onSave,
  onClose,
}: {
  open: boolean;
  workspaceName: string;
  isGit: boolean;
  existing?: WorkspaceThread | null;
  existingBranches?: string[];
  onSave: (input: { name: string; gitBranch?: string; gitMode?: ThreadGitMode }) => Promise<void>;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [gitMode, setGitMode] = useState<ThreadGitMode>("main");
  const [branch, setBranch] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setName(existing?.name ?? "");
    if (existing?.gitBranch) {
      setGitMode("existing_branch");
      setBranch(existing.gitBranch);
    } else {
      setGitMode("main");
      setBranch("");
    }
  }, [open, existing]);

  async function handleSubmit() {
    const trimmed = name.trim();
    if (!trimmed) {
      notify({ tone: "error", message: "Enter a unique thread name." });
      return;
    }
    setBusy(true);
    try {
      const gitBranch = isGit && gitMode !== "main" ? branch.trim() || undefined : undefined;
      await onSave({ name: trimmed, gitBranch, gitMode });
      onClose();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>
            {existing ? `Rename "${existing.name}"` : `New thread in ${workspaceName}`}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Field label="Thread name">
            <Input
              autoFocus
              placeholder="Feature work"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </Field>

          {!existing && isGit ? (
            <>
              <Field label="Git branch (optional)">
                <OptionSelect
                  value={gitMode}
                  onValueChange={(v) => setGitMode(v as ThreadGitMode)}
                  options={[
                    { value: "main", label: "Stay on main checkout" },
                    { value: "new_branch", label: "Create new branch + worktree" },
                    ...(existingBranches.length > 0
                      ? [{ value: "existing_branch", label: "Attach existing branch" }]
                      : []),
                  ]}
                />
              </Field>
              {gitMode === "new_branch" ? (
                <Field label="New branch name">
                  <Input
                    placeholder="feat/my-thread"
                    value={branch}
                    onChange={(e) => setBranch(e.target.value)}
                  />
                </Field>
              ) : null}
              {gitMode === "existing_branch" ? (
                <Field label="Existing branch">
                  <OptionSelect
                    value={branch}
                    onValueChange={setBranch}
                    options={existingBranches.map((b) => ({ value: b, label: b }))}
                  />
                </Field>
              ) : null}
              <Text size="meta" tone="muted" wrap>
                Each thread name must be unique within this workspace. Closing a conversation tab
                only hides it; archive or delete conversations from the sidebar.
              </Text>
            </>
          ) : (
            <Text size="meta" tone="muted" wrap>
              Each thread name must be unique within this workspace.
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !name.trim()}
            onClick={() => void handleSubmit()}
          >
            {existing ? "Save" : "Create thread"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
