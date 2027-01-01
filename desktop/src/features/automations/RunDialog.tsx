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
import type { InputField } from "@misty/agent-kit/workflows";
import { GivenFields } from "./ApprovalCard";

/** Asks for what the workflow needs before it runs. */
export function RunDialog({
  fields,
  values,
  onRun,
  onClose,
}: {
  fields: readonly InputField[];
  /** What was given the last time. */
  values: Record<string, unknown>;
  onRun(values: Record<string, unknown>): void;
  onClose(): void;
}) {
  const [given, setGiven] = useState(values);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm" layout="scroll">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            onRun(given);
          }}
        >
          <DialogHeader>
            <DialogTitle>Run with</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <GivenFields fields={fields} values={given} onChange={setGiven} />
            </div>
          </DialogBody>
          <DialogFooter>
            <Button type="submit" variant="primary">
              Run
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
