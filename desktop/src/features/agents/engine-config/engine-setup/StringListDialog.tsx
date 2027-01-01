import { X } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  FieldError,
  IconButton,
  Input,
  ListRow,
  RowGroup,
  RowTools,
} from "@misty-ui/desktop";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import { errorText } from "@shared/lib/format";

/** Edits a list of words an agent is started with. */
export function StringListDialog({
  title,
  note,
  entries,
  empty,
  inputLabel,
  placeholder,
  refuse,
  save,
  onClose,
}: {
  title: ReactNode;
  note?: ReactNode;
  entries: readonly string[];
  empty: string;
  inputLabel: string;
  placeholder: string;
  /** Why an entry can't be added. */
  refuse?: (entry: string, entries: readonly string[]) => string | undefined;
  save: (entries: string[]) => Promise<void>;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState([...entries]);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  const add = () => {
    const entry = adding.trim();
    if (!entry) return;
    const refused = refuse?.(entry, draft) ?? "";
    setError(refused);
    if (refused) return;
    setDraft((list) => [...list, entry]);
    setAdding("");
  };
  const commit = async () => {
    setSaving(true);
    setError("");
    try {
      await save(draft);
      notifyCliConfigChanged();
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };
  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          {note}
          <RowGroup>
            {draft.length === 0 ? (
              <EmptyState inline line={empty} />
            ) : (
              draft.map((entry, index) => (
                <ListRow
                  key={`${entry}-${index}`}
                  label={entry}
                  trailing={
                    <RowTools>
                      <IconButton
                        label={`Remove ${entry}`}
                        onClick={() => setDraft((list) => list.filter((_, at) => at !== index))}
                      >
                        <X />
                      </IconButton>
                    </RowTools>
                  }
                />
              ))
            )}
          </RowGroup>
          <div className="grid gap-1.5">
            <div className="flex items-center gap-2">
              <Input
                aria-label={inputLabel}
                aria-invalid={error ? true : undefined}
                placeholder={placeholder}
                value={adding}
                spellCheck={false}
                onChange={(event) => {
                  setAdding(event.target.value);
                  setError("");
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                    event.preventDefault();
                    add();
                  }
                }}
              />
              <Button disabled={!adding.trim()} onClick={add}>
                Add
              </Button>
            </div>
            <FieldError message={error} />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving} onClick={() => void commit()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
