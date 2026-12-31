import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  ListRow,
  RowGroupSection,
} from "@misty-ui/desktop";
import { sourcesAPI, type Source } from "@/features/file-access";
import { messageOf } from "@/features/file-manager/format";
import { leftOutFix, whyLeftOut, type LeftOut } from "@/features/file-manager/views/leftOut";
import { nameOf, parentOf } from "@/features/file-manager/model";

export function LeftOutDialog({
  source,
  folders,
  onClose,
}: {
  source: Source;
  folders: LeftOut[];
  onClose(): void;
}) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const lookAgain = async () => {
    setBusy(true);
    setError("");
    try {
      await sourcesAPI.rescan(source.id);
      onClose();
    } catch (cause) {
      setError(messageOf(cause, "It couldn't be looked at again."));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Folders not listed in ${source.name}`}</DialogTitle>
          <DialogDescription>{leftOutFix(folders)}</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <RowGroupSection title="Folders">
            {folders.map(({ path, why }) => (
              <ListRow
                key={path}
                label={nameOf(path)}
                description={`${whyLeftOut[why]}, in ${path.includes("/") ? parentOf(path) : source.name}`}
              />
            ))}
          </RowGroupSection>
        </DialogBody>
        {error ? <FieldError message={error} /> : null}
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Close
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void lookAgain()}>
            Look again
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
