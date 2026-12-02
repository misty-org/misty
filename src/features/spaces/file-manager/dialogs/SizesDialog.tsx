import { useEffect, useState } from "react";
import {
  BackButton,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  ListRow,
  ListRowSkeleton,
  Meter,
  RowGroup,
} from "@misty/ui";
import { disk, sourcesAPI } from "@/features/files";
import { countText, formatBytes, messageOf } from "@/features/spaces/file-manager/format";
import { nameOf, parentOf } from "@/features/spaces/file-manager/model";
import { newOpId } from "@/features/spaces/file-manager/use_operations";

export type SizesRoot =
  { kind: "disk"; path: string } | { kind: "source"; source: string; name: string; path: string };

type Part = { name: string; path: string; folder: boolean; bytes: number; items: number };

const trimmed = (path: string) => path.replace(/^\/+|\/+$/g, "");

export function SizesDialog({ root, onClose }: { root: SizesRoot; onClose(): void }) {
  const [at, setAt] = useState(root.path);
  const [parts, setParts] = useState<Part[] | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let live = true;
    const opId = newOpId();
    setParts(null);
    setError("");
    const asked =
      root.kind === "disk" ? disk.sizeTree(at, opId) : sourcesAPI.sizeTree(root.source, at);
    void asked.then(
      (found) => live && setParts(found),
      (cause) => live && setError(messageOf(cause, "Sizes couldn't be measured.")),
    );
    return () => {
      if (live && root.kind === "disk") void disk.cancel(opId).catch(() => undefined);
      live = false;
    };
  }, [root, at, attempt]);

  const top = root.kind === "disk" ? at === root.path : trimmed(at) === trimmed(root.path);
  const here = root.kind === "disk" ? nameOf(at) : trimmed(at) ? nameOf(trimmed(at)) : root.name;
  const total = parts?.reduce((sum, part) => sum + part.bytes, 0) ?? 0;
  const up = () => setAt(root.kind === "disk" ? parentOf(at) : parentOf(trimmed(at)));

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{parts ? `${here}, ${formatBytes(total)}` : here}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            {!top ? <BackButton onClick={up} /> : null}
            {error ? (
              <ErrorState
                inline
                title="Sizes couldn't be measured"
                line={error}
                action={{
                  label: "Try again",
                  variant: "secondary",
                  onClick: () => setAttempt((n) => n + 1),
                }}
              />
            ) : parts === null ? (
              <ListRowSkeleton label="Measuring sizes" lines={2} />
            ) : parts.length === 0 ? (
              <EmptyState inline title="Empty" line="Nothing takes any room here." />
            ) : (
              <RowGroup>
                {parts.map((part) => (
                  <ListRow
                    key={part.path}
                    label={part.name}
                    description={
                      part.folder
                        ? `${formatBytes(part.bytes)}, ${countText(part.items)}`
                        : formatBytes(part.bytes)
                    }
                    trailing={
                      <span className="w-24">
                        <Meter
                          label={`${part.name}'s share`}
                          share={total ? part.bytes / total : 0}
                          high={2}
                          full={2}
                        />
                      </span>
                    }
                    onOpen={part.folder ? () => setAt(part.path) : undefined}
                  />
                ))}
              </RowGroup>
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
