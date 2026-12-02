import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  PaneLoading,
  PropertyList,
} from "@misty/ui";
import { disk } from "@/features/files";
import { messageOf } from "@/features/spaces/file-manager/format";
import { newOpId } from "@/features/spaces/file-manager/use_operations";

export function SpeedDialog({
  path,
  name,
  onClose,
}: {
  path: string;
  name: string;
  onClose(): void;
}) {
  const [speed, setSpeed] = useState<{ writeMbps: number; readMbps: number } | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let live = true;
    const opId = newOpId();
    void disk.speedTest(path, opId).then(
      (found) => live && setSpeed(found),
      (cause) => live && setError(messageOf(cause, "The speed couldn't be measured.")),
    );
    return () => {
      if (live) void disk.cancel(opId).catch(() => undefined);
      live = false;
    };
  }, [path]);

  const rate = (value: number) => `${Math.round(value)} MB/s`;

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Speed of ${name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {error ? (
            <ErrorState inline title="The speed couldn't be measured" line={error} />
          ) : speed === null ? (
            <PaneLoading inline label={`Testing ${name}`} />
          ) : (
            <PropertyList
              layout="info"
              label="Speed"
              items={[
                { label: "Writing", value: rate(speed.writeMbps) },
                { label: "Reading", value: rate(speed.readMbps) },
              ]}
            />
          )}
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
