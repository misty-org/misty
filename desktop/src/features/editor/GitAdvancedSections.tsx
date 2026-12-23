import { useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  ChoiceGroup,
  EmptyState,
  Field,
  Input,
  ListRow,
  Separator,
  Surface,
  Text,
} from "@misty/ui";
import { GitBranch, History, Layers, Package, RotateCcw } from "lucide-react";
import type { PendingPreviewAction } from "./GitBranchesSection";
import type {
  ProjectGitBisectStatus,
  ProjectGitLfsStatus,
  ProjectGitLostCommit,
  ProjectGitRebaseStatus,
  ProjectGitSubmoduleItem,
  ProjectGitWorktreeItem,
} from "./project_access";

export function GitRebaseAndResetSection({
  rebaseStatus,
  initialRef,
  busy,
  onOpenInteractiveRebase,
  onRebaseContinue,
  onRebaseSkip,
  onRebaseAbort,
  onRequestPreview,
}: {
  rebaseStatus: ProjectGitRebaseStatus | null;
  initialRef?: string;
  busy: boolean;
  onOpenInteractiveRebase(onto: string): void;
  onRebaseContinue(): Promise<void>;
  onRebaseSkip(): Promise<void>;
  onRebaseAbort(): Promise<void>;
  onRequestPreview(action: PendingPreviewAction): void;
}) {
  const [onto, setOnto] = useState(initialRef || "main");
  const [resetTarget, setResetTarget] = useState(initialRef || "HEAD~1");
  const [resetMode, setResetMode] = useState<"soft" | "mixed" | "hard">("mixed");

  return (
    <div className="flex flex-col gap-3">
      {rebaseStatus?.active ? (
        <Surface tone="well" radius="md" className="flex flex-col gap-2 p-3">
          <div className="flex items-center justify-between gap-2">
            <Text size="control" weight="semibold">
              Rebase in progress
            </Text>
            <Badge tone="amber">{rebaseStatus.remaining} remaining</Badge>
          </div>
          {rebaseStatus.pausedReason ? (
            <Text size="meta" tone="muted" wrap>
              {rebaseStatus.pausedReason}
            </Text>
          ) : null}
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="danger" disabled={busy} onClick={() => void onRebaseAbort()}>
              Abort and restore
            </Button>
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => void onRebaseSkip()}>
              Skip commit
            </Button>
            <Button size="sm" variant="primary" disabled={busy} onClick={() => void onRebaseContinue()}>
              Continue rebase
            </Button>
          </div>
        </Surface>
      ) : (
        <div className="flex flex-col gap-2">
          <Text size="meta" tone="muted" weight="medium">
            Interactive rebase
          </Text>
          <div className="flex items-end gap-2">
            <Field label="Rebase onto" className="flex-1">
              <Input
                value={onto}
                onChange={(e) => setOnto(e.target.value)}
                placeholder="main or HEAD~5"
              />
            </Field>
            <Button
              variant="primary"
              disabled={busy || !onto.trim()}
              onClick={() => onOpenInteractiveRebase(onto.trim())}
            >
              Plan rebase…
            </Button>
          </div>
        </div>
      )}
      <Separator />
      <div className="flex flex-col gap-2">
        <Text size="meta" tone="muted" weight="medium">
          Reset current branch
        </Text>
        <Field label="Target commit or ref">
          <Input
            value={resetTarget}
            onChange={(e) => setResetTarget(e.target.value)}
            placeholder="HEAD~1 or commit SHA"
          />
        </Field>
        <div className="flex items-center justify-between gap-2">
          <ChoiceGroup
            label="Reset mode"
            value={resetMode}
            onChange={(v) => setResetMode(v as "soft" | "mixed" | "hard")}
            options={[
              { value: "soft", label: "Soft" },
              { value: "mixed", label: "Mixed" },
              { value: "hard", label: "Hard" },
            ]}
          />
          <Button
            variant={resetMode === "hard" ? "danger" : "primary"}
            disabled={busy || !resetTarget.trim()}
            onClick={() =>
              onRequestPreview({
                preview: { kind: "reset", target: resetTarget.trim(), mode: resetMode },
                confirmLabel: `Reset (${resetMode})`,
                danger: resetMode === "hard",
                execute: async () => undefined,
              })
            }
          >
            Reset branch
          </Button>
        </div>
      </div>
    </div>
  );
}

export function GitBisectAndWorktreesSection({
  bisect,
  worktrees,
  busy,
  onBisectStart,
  onBisectMark,
  onBisectReset,
  onWorktreeAdd,
  onWorktreeRemove,
}: {
  bisect: ProjectGitBisectStatus | null;
  worktrees: readonly ProjectGitWorktreeItem[];
  busy: boolean;
  onBisectStart(bad: string, good: string): Promise<void>;
  onBisectMark(verdict: "good" | "bad" | "skip"): Promise<void>;
  onBisectReset(): Promise<void>;
  onWorktreeAdd(path: string, branch: string, createBranch: boolean): Promise<void>;
  onWorktreeRemove(path: string, force: boolean): Promise<void>;
}) {
  const [badRef, setBadRef] = useState("HEAD");
  const [goodRef, setGoodRef] = useState("");
  const [wtPath, setWtPath] = useState("");
  const [wtBranch, setWtBranch] = useState("");
  const [wtCreate, setWtCreate] = useState(true);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <Text size="meta" tone="muted" weight="medium">
            Git bisect
          </Text>
          {bisect?.active ? <Badge tone="amber">Active at {bisect.currentSha}</Badge> : null}
        </div>
        {bisect?.active ? (
          <Surface tone="well" radius="md" className="flex flex-col gap-2 p-3">
            {bisect.message ? (
              <Text size="meta" tone="muted" wrap>
                {bisect.message}
              </Text>
            ) : null}
            <div className="flex justify-end gap-1.5">
              <Button size="sm" variant="quiet" disabled={busy} onClick={() => void onBisectReset()}>
                End bisect
              </Button>
              <Button size="sm" variant="secondary" disabled={busy} onClick={() => void onBisectMark("skip")}>
                Skip
              </Button>
              <Button size="sm" variant="danger" disabled={busy} onClick={() => void onBisectMark("bad")}>
                Mark bad
              </Button>
              <Button size="sm" variant="primary" disabled={busy} onClick={() => void onBisectMark("good")}>
                Mark good
              </Button>
            </div>
          </Surface>
        ) : (
          <div className="flex items-end gap-2">
            <Field label="Bad commit" className="flex-1">
              <Input value={badRef} onChange={(e) => setBadRef(e.target.value)} placeholder="HEAD" />
            </Field>
            <Field label="Known good commit" className="flex-1">
              <Input
                value={goodRef}
                onChange={(e) => setGoodRef(e.target.value)}
                placeholder="v1.0.0 or SHA"
              />
            </Field>
            <Button
              variant="primary"
              disabled={busy || !badRef.trim() || !goodRef.trim()}
              onClick={() => void onBisectStart(badRef.trim(), goodRef.trim())}
            >
              Start bisect
            </Button>
          </div>
        )}
      </div>
      <Separator />
      <div className="flex flex-col gap-2">
        <Text size="meta" tone="muted" weight="medium">
          Worktrees ({worktrees.length})
        </Text>
        <div className="flex items-end gap-2">
          <Field label="Folder path" className="flex-1">
            <Input
              value={wtPath}
              onChange={(e) => setWtPath(e.target.value)}
              placeholder="../my-repo-feature"
            />
          </Field>
          <Field label="Branch" className="w-40">
            <Input
              value={wtBranch}
              onChange={(e) => setWtBranch(e.target.value)}
              placeholder="feature/name"
            />
          </Field>
        </div>
        <div className="flex items-center justify-between">
          <label className="flex cursor-pointer items-center gap-2">
            <Checkbox checked={wtCreate} onCheckedChange={(v) => setWtCreate(Boolean(v))} />
            <Text size="meta">Create new branch</Text>
          </label>
          <Button
            variant="primary"
            disabled={busy || !wtPath.trim() || !wtBranch.trim()}
            onClick={() =>
              void onWorktreeAdd(wtPath.trim(), wtBranch.trim(), wtCreate).then(() => {
                setWtPath("");
                setWtBranch("");
              })
            }
          >
            Add worktree
          </Button>
        </div>
        {worktrees.length === 0 ? (
          <EmptyState icon={Layers} title="No linked worktrees" />
        ) : (
          worktrees.map((wt) => (
            <ListRow
              key={wt.path}
              label={wt.branch ?? (wt.detached ? "Detached HEAD" : wt.path)}
              badge={wt.main ? <Badge tone="blue">Main</Badge> : undefined}
              description={wt.path}
              trailing={
                !wt.main ? (
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() => void onWorktreeRemove(wt.path, false)}
                  >
                    Remove
                  </Button>
                ) : null
              }
            />
          ))
        )}
      </div>
    </div>
  );
}

export function GitSubmodulesLfsAndLostSection({
  mode,
  submodules,
  lfs,
  lostCommits,
  busy,
  onUpdateSubmodules,
  onLfsPull,
  onLfsTrack,
  onRecoverCommit,
}: {
  mode: "submodulesLfs" | "lost";
  submodules: readonly ProjectGitSubmoduleItem[];
  lfs: ProjectGitLfsStatus | null;
  lostCommits: readonly ProjectGitLostCommit[];
  busy: boolean;
  onUpdateSubmodules(): Promise<void>;
  onLfsPull(): Promise<void>;
  onLfsTrack(pattern: string): Promise<void>;
  onRecoverCommit(sha: string, branchName: string): Promise<void>;
}) {
  const [lfsPattern, setLfsPattern] = useState("");
  const [recovering, setRecovering] = useState<string | null>(null);
  const [branchName, setBranchName] = useState("");

  if (mode === "submodulesLfs") {
    return (
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between">
          <Text size="meta" tone="muted" weight="medium">
            Submodules ({submodules.length})
          </Text>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            onClick={() => void onUpdateSubmodules()}
          >
            Init and update
          </Button>
        </div>
        {submodules.length === 0 ? (
          <EmptyState icon={Package} title="No submodules in this repository" />
        ) : (
          submodules.map((sub) => (
            <ListRow
              key={sub.path}
              label={sub.path}
              description={`${sub.sha.slice(0, 7)}${sub.describe ? ` (${sub.describe})` : ""}`}
              badge={<Badge tone={sub.status === "clean" ? undefined : "amber"}>{sub.status}</Badge>}
            />
          ))
        )}
        <Separator />
        <div className="flex items-center justify-between">
          <Text size="meta" tone="muted" weight="medium">
            Git LFS
          </Text>
          {lfs?.installed ? (
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => void onLfsPull()}>
              Pull LFS objects
            </Button>
          ) : null}
        </div>
        {!lfs || !lfs.installed ? (
          <Surface tone="well" radius="md" className="p-3">
            <Text size="meta" tone="muted" wrap>
              {lfs?.installHint ?? "Git LFS is not installed on this computer."}
            </Text>
          </Surface>
        ) : (
          <div className="flex flex-col gap-2">
            <div className="flex items-end gap-2">
              <Field label="Track file pattern with LFS" className="flex-1">
                <Input
                  value={lfsPattern}
                  onChange={(e) => setLfsPattern(e.target.value)}
                  placeholder="*.psd or assets/**"
                />
              </Field>
              <Button
                variant="primary"
                disabled={busy || !lfsPattern.trim()}
                onClick={() => void onLfsTrack(lfsPattern.trim()).then(() => setLfsPattern(""))}
              >
                Track
              </Button>
            </div>
            <Text size="caption" tone="muted">
              {lfs.trackedPatterns.length} tracked pattern
              {lfs.trackedPatterns.length === 1 ? "" : "s"}, {lfs.files.length} LFS file
              {lfs.files.length === 1 ? "" : "s"}
            </Text>
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <Text size="meta" tone="muted" wrap>
        Recover commits from Git reflog or unreachable/dangling objects into a new branch.
      </Text>
      {lostCommits.length === 0 ? (
        <EmptyState icon={History} title="No reflog or dangling commits found" />
      ) : (
        lostCommits.map((item) => (
          <div key={item.sha} className="flex flex-col gap-1.5">
            <ListRow
              leading={item.source === "dangling" ? RotateCcw : GitBranch}
              label={`${item.shortSha} ${item.subject}`}
              badge={
                <Badge tone={item.source === "dangling" ? "amber" : undefined}>
                  {item.source === "dangling" ? "Dangling" : "Reflog"}
                </Badge>
              }
              description={item.reflogAction ?? item.author}
              trailing={
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy}
                  onClick={() => {
                    setRecovering(item.sha);
                    setBranchName(`recover/${item.shortSha}`);
                  }}
                >
                  Recover
                </Button>
              }
            />
            {recovering === item.sha ? (
              <div className="flex items-center justify-end gap-2 px-2 pb-1">
                <Input
                  value={branchName}
                  onChange={(e) => setBranchName(e.target.value)}
                  aria-label="Recovery branch name"
                  className="flex-1"
                />
                <Button size="sm" variant="quiet" onClick={() => setRecovering(null)}>
                  Cancel
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  disabled={busy || !branchName.trim()}
                  onClick={() =>
                    void onRecoverCommit(item.sha, branchName.trim()).then(() =>
                      setRecovering(null),
                    )
                  }
                >
                  Create branch
                </Button>
              </div>
            ) : null}
          </div>
        ))
      )}
    </div>
  );
}
