import { useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Textarea,
} from "@misty-ui/desktop";

/** A long paste opened to read or change. What is changed is kept when the window closes. */
export function PastedTextDialog({
  text,
  onClose,
}: {
  text: string;
  /** Called with the text as it is now, also when nothing changed. */
  onClose(text: string): void;
}) {
  const [value, setValue] = useState(text);
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose(value))}>
      <DialogContent size="lg" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Pasted text</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Textarea
            variant="code"
            aria-label="Pasted text"
            // A paste is as often prose as code, so long lines wrap.
            wrap="soft"
            rows={20}
            value={value}
            onChange={(event) => setValue(event.target.value)}
          />
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
