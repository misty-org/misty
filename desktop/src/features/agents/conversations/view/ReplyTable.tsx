import { useState, type ReactNode } from "react";
import { Download, Maximize2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Prose,
  ProseTable,
  RowTools,
  Surface,
  notify,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { saveTable, tableRows, type TableNode } from "./tableExport";

/** A table in a reply, which also opens over the whole window and saves as an Excel file. */
export function ReplyTable({ node, children }: { node?: TableNode; children?: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const save = () => {
    if (!node || saving) return;
    setSaving(true);
    void saveTable(tableRows(node))
      .catch((cause: unknown) => notify({ tone: "error", message: errorText(cause) }))
      .finally(() => setSaving(false));
  };
  return (
    <div className="group/table relative">
      <ProseTable>{children}</ProseTable>
      <div
        data-find-ignore=""
        className="absolute top-1 right-1 opacity-0 transition-opacity group-hover/table:opacity-100 focus-within:opacity-100"
      >
        <Surface tone="card" edge="hairline" radius="md" raised className="flex">
          <RowTools>
            <IconButton label="Open table full screen" onClick={() => setOpen(true)}>
              <Maximize2 />
            </IconButton>
            <IconButton label="Save as an Excel file" disabled={!node || saving} onClick={save}>
              <Download />
            </IconButton>
          </RowTools>
        </Surface>
      </div>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent size="media" aria-describedby={undefined}>
          <DialogHeader>
            <DialogTitle>Table</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Prose>
              <ProseTable>{children}</ProseTable>
            </Prose>
          </DialogBody>
          <DialogFooter>
            <Button icon={Download} disabled={!node || saving} onClick={save}>
              Save as an Excel file
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
