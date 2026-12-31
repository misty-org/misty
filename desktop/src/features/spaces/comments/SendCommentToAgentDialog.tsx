import { useMemo, useRef, useState } from "react";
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
  notify,
} from "@misty-ui/desktop";
import { commentDraftPort, type CommentDraftTarget } from "@/shared/lib/commentDraftPort";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { workDraftPort } from "@/shared/lib/workDraftPort";
import { formatCommentThreadForAgent, type AgentCommentPayload } from "./artifactCommentsApi";

function resolveDraftTargets(spaceId: string): CommentDraftTarget[] {
  const custom = commentDraftPort.maybe();
  if (custom) return custom.targets(spaceId);
  const work = workDraftPort.maybe();
  if (!work) return [];
  return work.targets().map((item) => ({
    id: item.id,
    name: item.name,
    kind: item.kind ?? "thread",
    folderPath: item.folderPath,
    branch: item.branch,
  }));
}

function targetGroupLabel(kind: CommentDraftTarget["kind"]): string {
  switch (kind) {
    case "bot":
      return "Bot";
    case "new-thread":
      return "New thread";
    default:
      return "Build thread";
  }
}

export function SendCommentToAgentDialog({
  payload,
  onClose,
}: {
  payload: AgentCommentPayload;
  onClose(): void;
}) {
  const initialDraft = useMemo(() => formatCommentThreadForAgent(payload), [payload]);
  const [text, setText] = useState(initialDraft);
  const [targets] = useState<CommentDraftTarget[]>(() => resolveDraftTargets(payload.spaceId));
  const [targetId, setTargetId] = useState(() => targets[0]?.id ?? "");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const submitting = useRef(false);

  const submit = async () => {
    if (submitting.current || !targetId || !text.trim()) return;
    submitting.current = true;
    setBusy(true);
    setError(undefined);
    try {
      const trimmed = text.trim();
      const custom = commentDraftPort.maybe();
      if (custom) {
        const result = await custom.insertDraft(targetId, trimmed, { navigate: true });
        if (result?.route) requestOpenRoute(result.route);
        notify({
          message: result?.targetName
            ? `Inserted comment thread into ${result.targetName}.`
            : "Inserted comment thread into draft.",
        });
        onClose();
        return;
      }
      const work = workDraftPort.maybe();
      if (!work) throw new Error("No Build threads or Bots are available right now.");
      work.open(targetId, trimmed);
      notify({ message: "Inserted comment thread into Build draft." });
      onClose();
    } catch (cause) {
      submitting.current = false;
      setBusy(false);
      setError(cause instanceof Error && cause.message ? cause.message : "Couldn't open draft.");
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
          <DialogTitle>Send comment to agent</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          {targets.length ? (
            <Field label="Destination">
              <OptionSelect
                aria-label="Destination"
                value={targetId}
                disabled={busy}
                placeholder="Choose a Build thread or Bot"
                onValueChange={(value) => {
                  setTargetId(value);
                  setError(undefined);
                }}
                options={targets.map((target) => ({
                  value: target.id,
                  label: `${target.name}, ${targetGroupLabel(target.kind)}`,
                }))}
              />
            </Field>
          ) : (
            <Text size="control" tone="muted" wrap>
              Add a folder in Build or create a Bot first, then try again.
            </Text>
          )}
          <Field label="Draft">
            <Textarea
              aria-label="Draft"
              rows={8}
              value={text}
              disabled={busy}
              onChange={(event) => setText(event.target.value)}
            />
          </Field>
          <Text size="meta" tone="muted" wrap>
            Inserted into the composer draft without sending. Review and send when ready.
          </Text>
          {error ? (
            <Text role="alert" tone="danger" size="control" wrap>
              {error}
            </Text>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !targetId || !text.trim()}
            onClick={() => void submit()}
          >
            Open draft
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
