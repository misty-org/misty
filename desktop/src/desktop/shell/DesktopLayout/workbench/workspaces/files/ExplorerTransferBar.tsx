import { useMemo, useState } from "react";
import { ArrowLeftRight } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  OptionSelect,
  OverflowFadeText,
  notify,
} from "@misty/ui";
import { confirmAction } from "@/shared/lib/confirm_action";
import { filesAPI } from "@/features/agents";
import {
  normalizeRepositoryPath,
  useRepositoryRegistry,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { extractDroppedFilePaths, planCrossCheckoutTransfer } from "./explorer_transfers";

export async function handleExplorerFileDrop(
  dataTransfer: DataTransfer,
  targetRoot: string,
  onDone: () => void,
): Promise<void> {
  const filePaths = Array.from(dataTransfer.files)
    .map((file) => (file as File & { path?: string }).path ?? "")
    .filter(Boolean);
  const paths = extractDroppedFilePaths({
    uriList: dataTransfer.getData("text/uri-list"),
    filePaths,
  });
  if (paths.length === 0 || !targetRoot) return;
  const approved = await confirmAction(
    `Import ${paths.length} dropped ${paths.length === 1 ? "item" : "items"} into ${targetRoot}?`,
  );
  if (!approved) return;
  try {
    for (const source of paths) {
      await filesAPI.paste(source, targetRoot);
    }
    notify({ message: `Imported ${paths.length} ${paths.length === 1 ? "item" : "items"}.` });
    onDone();
  } catch (cause) {
    notify({
      tone: "error",
      message: cause instanceof Error ? cause.message : "Could not import dropped files.",
    });
  }
}

export function ExplorerTransferBar({
  scope,
  sourceRoot,
  defaultPath,
  onDone,
}: {
  scope: string;
  sourceRoot: string;
  defaultPath?: string;
  onDone(): void;
}) {
  const repos = useRepositoryRegistry(scope);
  const normalizedSource = normalizeRepositoryPath(sourceRoot);
  const targets = useMemo(
    () => repos.filter((repo) => normalizeRepositoryPath(repo.path) !== normalizedSource),
    [repos, normalizedSource],
  );
  const [open, setOpen] = useState(false);
  const [targetRoot, setTargetRoot] = useState("");
  const [mode, setMode] = useState<"copy" | "move">("copy");
  const [pathsText, setPathsText] = useState(defaultPath ?? "");
  const [busy, setBusy] = useState(false);

  const selectedTarget = targetRoot || targets[0]?.path || "";
  const relativePaths = useMemo(
    () =>
      pathsText
        .split(/[\n,]/)
        .map((item) => item.trim())
        .filter(Boolean),
    [pathsText],
  );
  const plan = useMemo(
    () =>
      selectedTarget && relativePaths.length > 0
        ? planCrossCheckoutTransfer({
            sourceRoot,
            targetRoot: selectedTarget,
            relativePaths,
            mode,
          })
        : [],
    [mode, relativePaths, selectedTarget, sourceRoot],
  );

  if (targets.length === 0) return null;

  const handleTransfer = async () => {
    if (busy || plan.length === 0) return;
    const approved = await confirmAction(
      `${mode === "move" ? "Move" : "Copy"} ${plan.length} ${
        plan.length === 1 ? "item" : "items"
      } to ${selectedTarget}?`,
    );
    if (!approved) return;
    setBusy(true);
    try {
      for (const item of plan) {
        const targetDir = item.to.slice(0, item.to.lastIndexOf("/")) || selectedTarget;
        await filesAPI.paste(item.from, targetDir);
        if (item.mode === "move") {
          await filesAPI.trash(item.from);
        }
      }
      notify({
        message: `Transferred ${plan.length} ${plan.length === 1 ? "item" : "items"}.`,
      });
      setOpen(false);
      onDone();
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Could not complete transfer.",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button
        type="button"
        size="sm"
        variant="quiet"
        icon={ArrowLeftRight}
        onClick={() => {
          if (defaultPath && !pathsText) setPathsText(defaultPath);
          setOpen(true);
        }}
      >
        Transfer
      </Button>
      <Dialog open={open} onOpenChange={(next) => !busy && setOpen(next)}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>Transfer between checkouts</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-2.5">
            <OptionSelect
              aria-label="Target checkout"
              value={selectedTarget}
              options={targets.map((repo) => ({ value: repo.path, label: repo.name }))}
              onValueChange={setTargetRoot}
            />
            <OptionSelect
              aria-label="Transfer mode"
              value={mode}
              options={[
                { value: "copy", label: "Copy" },
                { value: "move", label: "Move" },
              ]}
              onValueChange={(value) => setMode(value === "move" ? "move" : "copy")}
            />
            <Input
              aria-label="Relative paths"
              value={pathsText}
              onChange={(e) => setPathsText(e.target.value)}
              placeholder="src/app.ts, README.md"
            />
            {plan.map((item) => (
              <div key={item.from} className="flex items-center justify-between gap-2">
                <OverflowFadeText className="text-caption">{`${item.from} -> ${item.to}`}</OverflowFadeText>
                {item.conflict && <Badge>Conflict</Badge>}
              </div>
            ))}
          </DialogBody>
          <DialogFooter>
            <Button
              type="button"
              variant="secondary"
              disabled={busy}
              onClick={() => setOpen(false)}
            >
              Cancel
            </Button>
            <Button
              type="button"
              variant="primary"
              disabled={busy || plan.length === 0}
              onClick={() => void handleTransfer()}
            >
              Confirm transfer
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
