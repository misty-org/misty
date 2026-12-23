import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  ChoiceGroup,
  EmptyState,
  Field,
  Input,
  ListRow,
  PaneLoading,
  Separator,
  Surface,
  Text,
} from "@misty/ui";
import { GitBranch, History, Layers, Package, RotateCcw } from "lucide-react";
import type {
  ProjectGitBisectStatus,
  ProjectGitLfsStatus,
  ProjectGitLostCommit,
  ProjectGitPreviewRequest,
  ProjectGitSubmoduleItem,
  ProjectGitWorktreeItem,
} from "./project_access";

export function GitRebaseAndResetSection({
  initialRef,
  busy,
  onPlanRebase,
  onPreview,
}: {
  initialRef?: string;
  busy: boolean;
  onPlanRebase(onto: string): void;
  onPreview(preview: ProjectGitPreviewRequest): void;
}) {
  const [onto, setOnto] = useState(initialRef || "main");
  const [resetTarget, setResetTarget] = useState(initialRef || "HEAD~1");
  const [resetMode, setResetMode] = useState<"soft" | "mixed" | "hard">("mixed");

  return (
    <div className="flex flex-col gap-3">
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
            onClick={() => onPlanRebase(onto.trim())}
          >
            Plan rebase…
          </Button>
        </div>
      </div>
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
              onPreview({ kind: "reset", target: resetTarget.trim(), mode: resetMode })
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
  onPreview,
  onBisectMark,
  onBisectReset,
}: {
  bisect: ProjectGitBisectStatus | null;
  worktrees: readonly ProjectGitWorktreeItem[];
  busy: boolean;
  onPreview(preview: ProjectGitPreviewRequest): void;
  onBisectMark(verdict: "good" | "bad" | "skip"): Promise<boolean>;
  onBisectReset(): Promise<boolean>;
}) {
  const [badRef, setBadRef] = useState("HEAD");
  const [goodRef, setGoodRef] = useState("");
  const [wtPath, setWtPath] = useState("");
  const [wtBranch, setWtBranch] = useState("");
  const [wtCreate, setWtCreate] = useState(true);

  useEffect(() => {
    setWtPath("");
    setWtBranch("");
  }, [worktrees.length]);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <Text size="meta" tone="muted" weight="medium">
            Git bisect
          </Text>
          {bisect?.culprit ? (
            <Badge tone="green">Found</Badge>
          ) : bisect?.active ? (
            <Badge tone="amber">In progress</Badge>
          ) : null}
        </div>
        {bisect?.active ? (
          <Surface tone="well" radius="md" className="flex flex-col gap-2 p-3">
            {bisect.message ? (
              <Text role="status" size="control" wrap>
                {bisect.message}
              </Text>
            ) : null}
            {!bisect.culprit && bisect.currentSha ? (
              <Text size="meta" tone="muted" wrap>
                {bisect.currentSha} {bisect.currentSubject}
              </Text>
            ) : null}
            <div className="flex justify-end gap-1.5">
              <Button
                size="sm"
                variant="quiet"
                disabled={busy}
                onClick={() => void onBisectReset()}
              >
                End bisect
              </Button>
              {!bisect.culprit
                ? (["skip", "bad", "good"] as const).map((verdict) => (
                    <Button
                      key={verdict}
                      size="sm"
                      variant="secondary"
                      disabled={busy}
                      onClick={() => void onBisectMark(verdict)}
                    >
                      {verdict === "skip" ? "Skip" : `Mark ${verdict}`}
                    </Button>
                  ))
                : null}
            </div>
          </Surface>
        ) : (
          <div className="flex items-end gap-2">
            <Field label="Bad commit" className="flex-1">
              <Input
                value={badRef}
                onChange={(e) => setBadRef(e.target.value)}
                placeholder="HEAD"
              />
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
              onClick={() =>
                onPreview({ kind: "bisectStart", bad: badRef.trim(), good: goodRef.trim() })
              }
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
              onPreview({
                kind: "worktreeAdd",
                path: wtPath.trim(),
                branch: wtBranch.trim(),
                createBranch: wtCreate,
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
                    onClick={() => onPreview({ kind: "worktreeRemove", path: wt.path })}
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
  /** Missing while Misty looks for them. */
  lostCommits?: readonly ProjectGitLostCommit[];
  busy: boolean;
  onUpdateSubmodules(): Promise<boolean>;
  onLfsPull(): Promise<boolean>;
  onLfsTrack(pattern: string): Promise<boolean>;
  onRecoverCommit(sha: string, branchName: string): Promise<boolean>;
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
              badge={
                <Badge tone={sub.status === "clean" ? undefined : "amber"}>{sub.status}</Badge>
              }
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
                onClick={() =>
                  void onLfsTrack(lfsPattern.trim()).then((ok) => {
                    if (ok) setLfsPattern("");
                  })
                }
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
        Commits no branch points at any more. Recover one onto a new branch.
      </Text>
      {!lostCommits ? (
        <PaneLoading inline label="Look for lost commits" />
      ) : lostCommits.length === 0 ? (
        <EmptyState icon={History} title="No lost commits" />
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
                    void onRecoverCommit(item.sha, branchName.trim()).then((ok) => {
                      if (ok) setRecovering(null);
                    })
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
