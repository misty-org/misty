import { useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  OptionSelect,
  Text,
  Textarea,
} from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { workDraftPort } from "@/shared/lib/work_draft_port";

const lastWorkspace = createDeviceSettingMap<string>({
  scope: "misty.work-draft.last-workspace.v1",
  normalize: (raw) => (typeof raw === "string" ? raw : undefined),
});

/** Reviews a prompt, then opens it unsent in a workspace the person picks. */
export function WorkDraftDialog({
  spaceId,
  title,
  prompt,
  notice,
  checkOwner,
  beforeOpen,
  onOpened,
  onClose,
}: {
  spaceId: string;
  title: string;
  prompt: string;
  notice?: string;
  checkOwner?(): void;
  beforeOpen?(): Promise<void>;
  onOpened?(): void;
  onClose(): void;
}) {
  const [text, setText] = useState(prompt);
  const [targets] = useState(() => workDraftPort.maybe()?.targets() ?? []);
  const [choice, setChoice] = useState(() => {
    const last = lastWorkspace.get(spaceId);
    if (targets.some((item) => item.id === last)) return last ?? "";
    return targets.length === 1 ? (targets[0]?.id ?? "") : "";
  });
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const submitting = useRef(false);
  const submit = async () => {
    if (submitting.current || !choice || !text.trim()) return;
    submitting.current = true;
    setBusy(true);
    setError(undefined);
    try {
      checkOwner?.();
      if (beforeOpen) {
        await beforeOpen();
        checkOwner?.();
      }
      workDraftPort.maybe()?.open(choice, text.trim());
      lastWorkspace.set(spaceId, choice);
      onOpened?.();
      onClose();
    } catch (cause) {
      submitting.current = false;
      setBusy(false);
      setError(cause instanceof Error ? cause.message : "Couldn’t open this draft.");
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !submitting.current) onClose();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          {notice && (
            <Text size="control" tone="muted" wrap>
              {notice}
            </Text>
          )}
          {targets.length ? (
            <Field label="Workspace">
              <OptionSelect
                aria-label="Workspace"
                value={choice}
                disabled={busy}
                placeholder="Choose a workspace"
                onValueChange={(value) => {
                  setChoice(value);
                  setError(undefined);
                }}
                options={targets.map(({ id, name }) => ({ value: id, label: name }))}
              />
            </Field>
          ) : (
            <Text size="control" tone="muted" wrap>
              Create a workspace in Work, then try again.
            </Text>
          )}
          <Field label="Draft">
            <Textarea
              aria-label="Draft"
              rows={6}
              value={text}
              disabled={busy}
              onChange={(event) => setText(event.target.value)}
            />
          </Field>
          <Text size="meta" tone="muted" wrap>
            Nothing is sent until you send it from Work.
          </Text>
          {error && (
            <Text role="alert" tone="danger" size="control" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !choice || !text.trim()}
            onClick={() => void submit()}
          >
            Open draft
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
