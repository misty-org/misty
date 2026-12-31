import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Button,
  Checkbox,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  InlineLink,
  Input,
  Text,
  WorkspaceBranchChoice,
} from "@misty-ui/desktop";
import { repositoryForgeAPI } from "@/features/agents/projectRepository";
import { useWorktreeDefaults } from "@/features/settings";
import {
  allowedWorkspaceRef,
  branchProblem,
  suggestedWorktreeBase,
  worktreeFolderName,
  worktreePrefix,
} from "@misty/work/workspaces/worktreeNames";
import { setRepoWorktreePrefix, useRepoWorktreePrefix } from "./worktreePrefs";
import { readRepoMistyConfig } from "./worktreeSettle";
import {
  composeWorktreeBranch,
  generateWorktreeSlug,
  readRepoExistingNames,
  resolveEffectiveBranchPrefix,
  resolveUniqueBranchName,
} from "./worktrees";

export function WorktreeBranchNameDialog({
  open,
  account,
  scope,
  repoName,
  repoPath,
  initialBranch,
  initialBase,
  initialCarryUncommitted = false,
  confirmLabel = "Create",
  title = "New worktree thread",
  onClose,
  onConfirm,
}: {
  open: boolean;
  account: string;
  scope: string;
  repoName: string;
  repoPath: string;
  initialBranch?: string;
  initialBase?: string;
  initialCarryUncommitted?: boolean;
  confirmLabel?: string;
  title?: string;
  onClose(): void;
  onConfirm(choice: { branch: string; base?: string; carryUncommitted?: boolean }): void;
}) {
  const { branchPrefix: personalPrefix, startFromRemote } = useWorktreeDefaults();
  const repoOverride = useRepoWorktreePrefix(scope, repoPath);
  const [mistyPrefix, setMistyPrefix] = useState<string | null | undefined>(undefined);
  const [existing, setExisting] = useState<{ branches: string[]; worktreeDirs: string[] }>({
    branches: [],
    worktreeDirs: [],
  });
  const [slug, setSlug] = useState(() => generateWorktreeSlug());
  const [edited, setEdited] = useState<string | undefined>(initialBranch);
  const [sourceKind, setSourceKind] = useState<"current" | "working-tree" | "branch">(
    initialCarryUncommitted ? "working-tree" : initialBase ? "branch" : "current",
  );
  const [baseOverride, setBaseOverride] = useState<string | undefined>(initialBase);
  const [carryUncommitted, setCarryUncommitted] = useState(initialCarryUncommitted);
  const [suggestedBase, setSuggestedBase] = useState("");
  const [editingRepoPrefix, setEditingRepoPrefix] = useState(false);
  const [repoPrefixDraft, setRepoPrefixDraft] = useState("");

  const effective = useMemo(
    () =>
      resolveEffectiveBranchPrefix({
        repoOverride,
        mistyJsonPrefix: mistyPrefix,
        personalPrefix,
      }),
    [mistyPrefix, personalPrefix, repoOverride],
  );

  const loadBranches = useCallback(async () => {
    if (!account || !repoPath) throw new Error("Choose a repository.");
    return repositoryForgeAPI.branches(repoPath, account);
  }, [account, repoPath]);

  useEffect(() => {
    if (!open || !repoPath) return;
    let active = true;
    setSlug(generateWorktreeSlug());
    setEdited(initialBranch);
    setBaseOverride(initialBase);
    setCarryUncommitted(initialCarryUncommitted);
    setSourceKind(initialCarryUncommitted ? "working-tree" : initialBase ? "branch" : "current");
    setSuggestedBase("");
    setEditingRepoPrefix(false);
    setRepoPrefixDraft(repoOverride ?? "");
    void readRepoMistyConfig(repoPath).then((cfg) => {
      if (active) setMistyPrefix(cfg?.worktree?.branchPrefix ?? null);
    });
    if (account) {
      void readRepoExistingNames(account, repoPath).then((names) => {
        if (active) setExisting(names);
      });
      if (startFromRemote && initialBase === undefined) {
        void loadBranches()
          .then(suggestedWorktreeBase)
          .catch(() => "")
          .then((ref) => {
            if (active) setSuggestedBase(ref);
          });
      }
    }
    return () => {
      active = false;
    };
  }, [
    account,
    initialBase,
    initialBranch,
    initialCarryUncommitted,
    loadBranches,
    open,
    repoOverride,
    repoPath,
    startFromRemote,
  ]);

  const generatedBranch = useMemo(
    () => composeWorktreeBranch(effective.prefix, slug),
    [effective.prefix, slug],
  );
  const branchInput = edited ?? generatedBranch;
  const resolved = useMemo(
    () => resolveUniqueBranchName(branchInput, existing.branches, existing.worktreeDirs),
    [branchInput, existing.branches, existing.worktreeDirs],
  );
  const baseValue = sourceKind === "branch" ? (baseOverride ?? suggestedBase) : "";
  const problem = branchProblem(branchInput);
  const baseValid =
    sourceKind !== "branch" || !baseValue.trim() || allowedWorkspaceRef(baseValue.trim(), "base");
  const valid = !problem && allowedWorkspaceRef(resolved.branch, "existing") && baseValid;
  const validatedRepoPrefix = worktreePrefix(repoPrefixDraft);

  const saveRepoPrefix = () => {
    if (validatedRepoPrefix === null) return;
    setRepoWorktreePrefix(scope, repoPath, validatedRepoPrefix);
    setEditingRepoPrefix(false);
  };

  const clearRepoPrefix = () => {
    setRepoWorktreePrefix(scope, repoPath, undefined);
    setRepoPrefixDraft("");
    setEditingRepoPrefix(false);
  };

  const submit = () => {
    if (!valid) return;
    onConfirm({
      branch: resolved.branch,
      base: sourceKind === "branch" ? baseValue.trim() || undefined : undefined,
      carryUncommitted: sourceKind === "working-tree" || carryUncommitted,
    });
    onClose();
  };

  const prefixSourceLabel =
    effective.source === "repo"
      ? effective.prefix
        ? `Repository prefix (${effective.prefix}/)`
        : "Repository prefix (none)"
      : effective.source === "misty-json"
        ? `From misty.json (${effective.prefix}/)`
        : effective.source === "personal"
          ? `Personal prefix (${effective.prefix}/)`
          : "No branch prefix";

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Text size="meta" tone="muted" wrap>
              Creates an isolated checkout inside {repoName} under .worktrees/
              {worktreeFolderName(resolved.branch || "branch")}.
            </Text>
            <Field label="Branch name" error={problem}>
              <Input
                autoFocus
                maxLength={101}
                value={branchInput}
                onChange={(event) => setEdited(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && valid) {
                    event.preventDefault();
                    submit();
                  }
                }}
                placeholder={generatedBranch}
              />
            </Field>
            {resolved.renamed ? (
              <Text size="caption" tone="muted" wrap>
                {branchInput.trim()} already exists, so Misty will use {resolved.branch} instead.
              </Text>
            ) : null}
            <Field label="Start from">
              <ChoiceGroup<"current" | "working-tree" | "branch">
                label="Start from"
                value={sourceKind}
                onChange={(next) => {
                  setSourceKind(next);
                  if (next === "working-tree") setCarryUncommitted(true);
                  else if (next === "current") setCarryUncommitted(false);
                }}
                options={[
                  { value: "current", label: "Current HEAD" },
                  { value: "working-tree", label: "Working tree" },
                  { value: "branch", label: "Branch…" },
                ]}
              />
            </Field>
            {sourceKind === "working-tree" ? (
              <Text size="caption" tone="muted" wrap>
                Copies your current staged, unstaged, and untracked changes into the new worktree
                while leaving the main checkout intact.
              </Text>
            ) : null}
            {sourceKind === "branch" ? (
              <>
                <WorkspaceBranchChoice
                  mode="base"
                  disabled={false}
                  value={baseValue}
                  onChange={setBaseOverride}
                  load={loadBranches}
                  allowed={allowedWorkspaceRef}
                />
                {!baseValid ? (
                  <FieldError message="Choose a valid starting branch or commit." />
                ) : null}
                <label className="flex cursor-pointer items-center gap-2">
                  <Checkbox
                    checked={carryUncommitted}
                    onCheckedChange={(v) => setCarryUncommitted(v === true)}
                  />
                  <Text size="caption" tone="muted">
                    Also carry uncommitted changes from working tree
                  </Text>
                </label>
              </>
            ) : null}
            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted" wrap>
                  {prefixSourceLabel}
                </Text>
                <InlineLink
                  onClick={() => {
                    setRepoPrefixDraft(repoOverride ?? (mistyPrefix || ""));
                    setEditingRepoPrefix((prev) => !prev);
                  }}
                >
                  {editingRepoPrefix ? "Hide" : "Set repo prefix"}
                </InlineLink>
              </div>
              {editingRepoPrefix ? (
                <div className="flex flex-col gap-2">
                  <Input
                    aria-label="Repository branch prefix"
                    aria-invalid={validatedRepoPrefix === null}
                    value={repoPrefixDraft}
                    maxLength={100}
                    placeholder="No prefix for this repository"
                    onChange={(event) => setRepoPrefixDraft(event.target.value)}
                  />
                  {validatedRepoPrefix === null ? (
                    <FieldError message="Use a valid Git prefix of up to 99 characters." />
                  ) : null}
                  <div className="flex items-center justify-end gap-2">
                    {repoOverride !== undefined ? (
                      <Button variant="quiet" size="sm" onClick={clearRepoPrefix}>
                        Use default
                      </Button>
                    ) : null}
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={validatedRepoPrefix === null}
                      onClick={saveRepoPrefix}
                    >
                      Save prefix
                    </Button>
                  </div>
                </div>
              ) : null}
            </div>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!valid} onClick={submit}>
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
