// Adapted from Orca source-control/sync/explain-commit-with-agent. A person
// explicitly chooses a private thread and reviews the draft before sending.
import { writerId } from "./source_writers";
import { useEffect, useRef, useState } from "react";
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
  PaneLoading,
  Text,
  Textarea,
} from "@misty/ui";
import {
  draftRequestForLocalAgent,
  listLocalAgentDraftTargets,
  type LocalAgentDraftTarget,
} from "@/features/agents";

export function ReviewAgentDraft({
  spaceId,
  title,
  prompt,
  defaultTarget,
  checkOwner,
  beforeOpen,
  onOpened,
  onClose,
}: {
  spaceId: string;
  title: string;
  prompt: string;
  defaultTarget?: string;
  checkOwner?(): void;
  beforeOpen?(): Promise<void>;
  onOpened?(): void;
  onClose(): void;
}) {
  const [text, setText] = useState(prompt);
  const [targets, setTargets] = useState<LocalAgentDraftTarget[]>();
  const [error, setError] = useState<string>();
  const [choice, setChoice] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const submitting = useRef(false);
  useEffect(() => {
    let live = true;
    setError(undefined);
    setTargets(undefined);
    setChoice("");
    void listLocalAgentDraftTargets(spaceId).then(
      (items) => {
        if (!live) return;
        const matching = items.filter((item) => item.spaceId === spaceId);
        setTargets(matching);
        if (defaultTarget) {
          const index = matching.findIndex((item) => writerId(item) === defaultTarget);
          if (index >= 0) setChoice(String(index));
          else if (matching.length)
            setError("Your preferred thread is unavailable. Choose a private thread.");
        } else if (matching.length === 1) setChoice("0");
      },
      (cause) => {
        if (live)
          setError(cause instanceof Error ? cause.message : "Couldn’t load private agent threads.");
      },
    );
    return () => {
      live = false;
    };
  }, [spaceId, attempt, defaultTarget]);
  const target = choice === "" ? undefined : targets?.[Number(choice)];
  const submit = async () => {
    if (submitting.current || !target || !text.trim() || target.spaceId !== spaceId) return;
    submitting.current = true;
    setBusy(true);
    setError(undefined);
    try {
      if (beforeOpen) {
        checkOwner?.();
        await beforeOpen();
        checkOwner?.();
      }
      if (checkOwner) await draftRequestForLocalAgent(target, text.trim(), checkOwner);
      else await draftRequestForLocalAgent(target, text.trim());
      onOpened?.();
      onClose();
    } catch (cause) {
      submitting.current = false;
      setBusy(false);
      setError(cause instanceof Error ? cause.message : "Couldn’t open this private thread.");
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
          {!targets ? (
            !error && <PaneLoading inline label="Looking for private threads" />
          ) : !targets.length ? (
            <Text size="control" tone="muted" wrap>
              Open a private thread with one of your local agents in this Space, then try again.
            </Text>
          ) : (
            <Field label="Private agent thread">
              <OptionSelect
                aria-label="Private agent thread"
                value={choice}
                disabled={busy}
                placeholder="Choose a thread"
                onValueChange={(value) => {
                  setChoice(value);
                  setError(undefined);
                }}
                options={targets.map((target, i) => ({
                  value: String(i),
                  label: target.agentName + " / " + target.threadName,
                }))}
              />
            </Field>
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
            Review and send from Workbench. Opening the draft leaves folder access unchanged.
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
          {(error && !targets) || targets?.length === 0 ? (
            <Button onClick={() => setAttempt(attempt + 1)}>Try again</Button>
          ) : (
            <Button
              variant="primary"
              disabled={busy || !target || !text.trim()}
              onClick={() => void submit()}
            >
              Open draft
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
