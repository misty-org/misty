import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@misty-ui/desktop";
import { ArchiveView } from "@/features/file-manager/views/ArchiveView";
import { nameOf } from "@/features/file-manager/model";

export function ArchiveDialog({
  path,
  stamp,
  onExtract,
  onClose,
}: {
  path: string;
  stamp: number;
  /** Extracts these items beside the archive, or everything without any. */
  onExtract(items?: string[]): void;
  onClose(): void;
}) {
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const pick = (item: string, on: boolean) =>
    setPicked((now) => {
      const next = new Set(now);
      if (on) next.add(item);
      else next.delete(item);
      return next;
    });
  const extract = (items?: string[]) => {
    onExtract(items);
    onClose();
  };
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="media" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{nameOf(path)}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="relative size-full min-h-0">
            <ArchiveView path={path} stamp={stamp} picked={picked} onPick={pick} />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Close
          </Button>
          <Button variant="secondary" onClick={() => extract()}>
            Extract all
          </Button>
          <Button
            variant="primary"
            disabled={picked.size === 0}
            onClick={() => extract([...picked])}
          >
            Extract selected
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
