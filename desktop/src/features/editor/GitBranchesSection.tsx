import { useEffect, useState } from "react";
import { GripVertical } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  Input,
  ListRow,
  Separator,
  Surface,
  Text,
} from "@misty/ui";
import type { ProjectGitBranchesSnapshot, ProjectGitPreviewRequest } from "./project_access";

export type PendingPreviewAction = {
  preview: ProjectGitPreviewRequest;
  confirmLabel: string;
  danger?: boolean;
  execute(): Promise<void>;
};

export function GitBranchesSection({
  snapshot,
  busy,
  initialStartPoint,
  onCreate,
  onSwitch,
  onRequestPreview,
  onOpenInteractiveRebase,
}: {
  snapshot: ProjectGitBranchesSnapshot | null;
  busy: boolean;
  initialStartPoint?: string;
  onCreate(name: string, startPoint: string, checkout: boolean): Promise<void>;
  onSwitch(name: string): Promise<void>;
  onRequestPreview(action: PendingPreviewAction): void;
  onOpenInteractiveRebase?(onto: string): void;
}) {
  const [newName, setNewName] = useState("");
  const [startPoint, setStartPoint] = useState(initialStartPoint ?? "");
  const [checkout, setCheckout] = useState(true);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [renameTo, setRenameTo] = useState("");
  const [forceDelete, setForceDelete] = useState(false);
  const [draggingBranch, setDraggingBranch] = useState<string | null>(null);
  const [hoverBranch, setHoverBranch] = useState<string | null>(null);
  const [dropPair, setDropPair] = useState<{ source: string; target: string } | null>(null);

  useEffect(() => {
    if (!draggingBranch) return;
    const onPointerUp = () => {
      if (hoverBranch && hoverBranch !== draggingBranch) {
        setDropPair({ source: draggingBranch, target: hoverBranch });
      }
      setDraggingBranch(null);
      setHoverBranch(null);
    };
    window.addEventListener("pointerup", onPointerUp, { once: true });
    return () => window.removeEventListener("pointerup", onPointerUp);
  }, [draggingBranch, hoverBranch]);

  const localBranches = (snapshot?.branches ?? []).filter((b) => !b.remote);
  const remoteBranches = (snapshot?.branches ?? []).filter((b) => b.remote);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2">
        <div className="flex items-end gap-2">
          <Field label="New branch name" className="flex-1">
            <Input
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="feature/my-change"
            />
          </Field>
          <Field label="From (optional)" className="w-40">
            <Input
              value={startPoint}
              onChange={(e) => setStartPoint(e.target.value)}
              placeholder="HEAD"
            />
          </Field>
        </div>
        <div className="flex items-center justify-between gap-2">
          <label className="flex cursor-pointer items-center gap-2">
            <Checkbox checked={checkout} onCheckedChange={(v) => setCheckout(Boolean(v))} />
            <Text size="meta">Switch to branch after creating</Text>
          </label>
          <Button
            variant="primary"
            disabled={busy || !newName.trim()}
            onClick={() =>
              void onCreate(newName.trim(), startPoint.trim(), checkout).then(() => setNewName(""))
            }
          >
            Create branch
          </Button>
        </div>
      </div>
      <Separator />
      <div className="flex items-center justify-between">
        <Text size="meta" tone="muted" weight="medium">
          Local branches ({localBranches.length}) — drag one branch onto another to merge or rebase
        </Text>
        <label className="flex cursor-pointer items-center gap-2">
          <Checkbox checked={forceDelete} onCheckedChange={(v) => setForceDelete(Boolean(v))} />
          <Text size="meta" tone="muted">
            Force delete unmerged
          </Text>
        </label>
      </div>
      {dropPair ? (
        <Surface tone="well" radius="md" className="flex items-center justify-between gap-2 px-3 py-2">
          <Text size="meta" wrap>
            Combine {dropPair.source} with {dropPair.target}?
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" variant="quiet" onClick={() => setDropPair(null)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => {
                const { source } = dropPair;
                setDropPair(null);
                onRequestPreview({
                  preview: { kind: "merge", source, squash: false },
                  confirmLabel: `Merge ${source}`,
                  execute: async () => undefined,
                });
              }}
            >
              Merge
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={busy}
              onClick={() => {
                const { target } = dropPair;
                setDropPair(null);
                if (onOpenInteractiveRebase) onOpenInteractiveRebase(target);
                else {
                  onRequestPreview({
                    preview: { kind: "rebase", onto: target },
                    confirmLabel: `Rebase onto ${target}`,
                    execute: async () => undefined,
                  });
                }
              }}
            >
              Rebase onto {dropPair.target}
            </Button>
          </div>
        </Surface>
      ) : null}
      <div className="flex flex-col gap-1">
        {localBranches.map((branch) => (
          <div
            key={branch.name}
            className="flex flex-col gap-1.5"
            onPointerEnter={() => draggingBranch && setHoverBranch(branch.name)}
            onPointerLeave={() => hoverBranch === branch.name && setHoverBranch(null)}
          >
            <ListRow
              selected={hoverBranch === branch.name && draggingBranch !== branch.name}
              leading={
                <span
                  onPointerDown={(event) => {
                    if (event.button !== 0 || busy) return;
                    event.stopPropagation();
                    setDraggingBranch(branch.name);
                  }}
                  aria-hidden="true"
                  className="flex cursor-grab items-center"
                >
                  <GripVertical />
                </span>
              }
              label={branch.name}
              badge={branch.current ? <Badge tone="blue">Current</Badge> : undefined}
              description={branch.upstream ? `Tracks ${branch.upstream}` : undefined}
              trailing={
                <div className="flex items-center gap-1">
                  {!branch.current ? (
                    <>
                      <Button
                        size="sm"
                        variant="quiet"
                        disabled={busy}
                        onClick={() => void onSwitch(branch.name)}
                      >
                        Switch
                      </Button>
                      <Button
                        size="sm"
                        variant="quiet"
                        disabled={busy}
                        onClick={() =>
                          onRequestPreview({
                            preview: { kind: "merge", source: branch.name, squash: false },
                            confirmLabel: `Merge ${branch.name}`,
                            execute: async () => undefined,
                          })
                        }
                      >
                        Merge
                      </Button>
                      {onOpenInteractiveRebase ? (
                        <Button
                          size="sm"
                          variant="quiet"
                          disabled={busy}
                          onClick={() => onOpenInteractiveRebase(branch.name)}
                        >
                          Rebase
                        </Button>
                      ) : null}
                    </>
                  ) : null}
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    onClick={() => {
                      setRenaming(branch.name);
                      setRenameTo(branch.name);
                    }}
                  >
                    Rename
                  </Button>
                  {!branch.current ? (
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={busy}
                      onClick={() =>
                        onRequestPreview({
                          preview: { kind: "deleteBranch", name: branch.name, force: forceDelete },
                          confirmLabel: "Delete branch",
                          danger: true,
                          execute: async () => undefined,
                        })
                      }
                    >
                      Delete
                    </Button>
                  ) : null}
                </div>
              }
            />
            {renaming === branch.name ? (
              <div className="flex items-center justify-end gap-2 px-2 pb-1">
                <Input
                  value={renameTo}
                  onChange={(e) => setRenameTo(e.target.value)}
                  aria-label="New branch name"
                  className="flex-1"
                />
                <Button size="sm" variant="quiet" onClick={() => setRenaming(null)}>
                  Cancel
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  disabled={busy || !renameTo.trim() || renameTo.trim() === branch.name}
                  onClick={() => {
                    const target = renameTo.trim();
                    setRenaming(null);
                    onRequestPreview({
                      preview: { kind: "renameBranch", oldName: branch.name, newName: target },
                      confirmLabel: "Rename branch",
                      execute: async () => undefined,
                    });
                  }}
                >
                  Rename
                </Button>
              </div>
            ) : null}
          </div>
        ))}
      </div>
      {remoteBranches.length > 0 ? (
        <>
          <Separator />
          <Text size="meta" tone="muted" weight="medium">
            Remote branches ({remoteBranches.length})
          </Text>
          <div className="flex flex-col gap-1">
            {remoteBranches.map((branch) => (
              <ListRow
                key={branch.name}
                label={branch.name}
                trailing={
                  <div className="flex items-center gap-1">
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() =>
                        onRequestPreview({
                          preview: { kind: "merge", source: branch.name, squash: false },
                          confirmLabel: `Merge ${branch.name}`,
                          execute: async () => undefined,
                        })
                      }
                    >
                      Merge
                    </Button>
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() => void onCreate(branch.localName, branch.name, true)}
                    >
                      Checkout
                    </Button>
                  </div>
                }
              />
            ))}
          </div>
        </>
      ) : null}
    </div>
  );
}
