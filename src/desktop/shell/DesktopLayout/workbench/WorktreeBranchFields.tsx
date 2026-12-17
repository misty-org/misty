// T3 WorktreesSettings at 3230a8a3 (MIT © 2026 T3 Tools Inc.) with
// Misty's explicit checkout form and Orca's branch picker.
import { useCallback, useEffect, useState } from "react";
import {
  Field,
  FieldError,
  Input,
  PaneLoading,
  Text,
  WorkspaceBranchChoice,
  type GitBranchCatalog,
} from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { useWorktreeDefaults } from "@/features/settings";
import { allowedWorkspaceRef } from "./worktrees";

// Suggest only refs that exist in this linked checkout. Never fetch, choose
// the first remote, or resolve a name that might also be a local branch.
export function suggestedWorktreeBase(catalog: GitBranchCatalog) {
  if (!catalog.current) return "";
  const ref = catalog.upstream || "refs/remotes/origin/" + catalog.current;
  return allowedWorkspaceRef(ref, "base") &&
    catalog.branches.some((row) => row.remote && "refs/remotes/" + row.name === ref)
    ? ref
    : "";
}

export function useWorktreeCreation({
  account,
  path,
  scope,
  newBranch,
  source,
}: {
  account: string;
  path?: string;
  scope: string;
  newBranch: boolean;
  source?: { branch: string; base?: string };
}) {
  const { branchPrefix, startFromRemote } = useWorktreeDefaults();
  const [name, setName] = useState(source?.branch);
  // undefined inherits the default. An explicitly cleared field means HEAD.
  const [override, setBase] = useState(source?.base);
  const [suggestion, setSuggestion] = useState<{ key: string; ref: string }>();
  const load = useCallback(async () => {
    if (!account || !path) throw new Error("Choose a checkout.");
    return repositoryForgeAPI.branches(path, account);
  }, [account, path]);
  const key =
    newBranch && account && path && startFromRemote && override === undefined
      ? JSON.stringify([account, scope, path])
      : "";
  useEffect(() => {
    if (!key || key === suggestion?.key) return;
    let active = true;
    void load()
      .then(suggestedWorktreeBase)
      .catch(() => "")
      .then((ref) => {
        if (active) setSuggestion({ key, ref });
      });
    return () => {
      active = false;
    };
  }, [key, load, suggestion?.key]);
  const branch = name ?? (branchPrefix ? branchPrefix + "/" : "");
  const pending = Boolean(key && suggestion?.key !== key);
  const base = override ?? (key && suggestion?.key === key ? suggestion.ref : "");
  const valid =
    !pending &&
    allowedWorkspaceRef(branch.trim(), "existing") &&
    (!base.trim() || allowedWorkspaceRef(base.trim(), "base"));
  const reset = () => {
    setName(undefined);
    setBase(undefined);
    setSuggestion(undefined);
  };
  return {
    branch,
    setName,
    base,
    setBase,
    valid,
    reset,
    load,
    pending,
    hint:
      !key || pending
        ? ""
        : base
          ? "Using the last fetched commit. You can choose a different base."
          : "No matching remote branch is available locally. Starting from HEAD.",
  };
}

export function WorktreeBranchFields({
  creation,
  disabled,
  label,
}: {
  creation: ReturnType<typeof useWorktreeCreation>;
  disabled: boolean;
  label: string;
}) {
  return (
    <>
      <Field
        label={label}
        error={
          creation.branch.trim() &&
          !creation.branch.endsWith("/") &&
          !allowedWorkspaceRef(creation.branch.trim(), "existing")
            ? "Enter a valid branch name."
            : undefined
        }
      >
        <Input
          autoFocus
          maxLength={101}
          value={creation.branch}
          disabled={disabled}
          onChange={(event) => creation.setName(event.target.value)}
          placeholder="feature-name"
        />
      </Field>
      <WorkspaceBranchChoice
        mode="base"
        disabled={disabled}
        value={creation.base}
        onChange={creation.setBase}
        load={creation.load}
        allowed={allowedWorkspaceRef}
      />
      {creation.pending && <PaneLoading inline label="Checking local branches" />}
      {creation.base.trim() && !allowedWorkspaceRef(creation.base.trim(), "base") && (
        <FieldError message="Choose a valid starting branch or commit." />
      )}
      {creation.hint && (
        <Text size="meta" tone="muted" wrap>
          {creation.hint}
        </Text>
      )}
    </>
  );
}
