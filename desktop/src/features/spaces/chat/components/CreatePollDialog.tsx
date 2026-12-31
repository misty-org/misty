import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  IconButton,
  Input,
  OptionSelect,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";

const durationOptions = [
  { value: "1", label: "1 hour" },
  { value: "4", label: "4 hours" },
  { value: "24", label: "24 hours" },
  { value: "72", label: "3 days" },
  { value: "168", label: "7 days" },
  { value: "0", label: "No end time" },
] as const;

export function CreatePollDialog({
  spaceId,
  conversationId,
  threadRootId,
  open,
  onOpenChange,
  initialQuestion = "",
}: {
  spaceId: string;
  conversationId?: string;
  threadRootId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialQuestion?: string;
}) {
  const [question, setQuestion] = useState(initialQuestion);
  const [options, setOptions] = useState<string[]>(["", ""]);
  const [allowMultiple, setAllowMultiple] = useState(false);
  const [durationHours, setDurationHours] = useState<string>("24");
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (open && initialQuestion) {
      setQuestion(initialQuestion);
    }
  }, [open, initialQuestion]);

  const filledOptions = options.map((o) => o.trim()).filter(Boolean);
  const canSubmit =
    question.trim().length > 0 &&
    filledOptions.length >= 2 &&
    filledOptions.length <= 10 &&
    !submitting;

  const reset = () => {
    setQuestion("");
    setOptions(["", ""]);
    setAllowMultiple(false);
    setDurationHours("24");
  };

  const handleSubmit = async () => {
    if (!canSubmit) return;
    setSubmitting(true);
    try {
      const hours = Number(durationHours);
      const endsAt =
        hours > 0 ? new Date(Date.now() + hours * 60 * 60_000).toISOString() : undefined;
      await spacesAPI.createPoll(spaceId, {
        conversation_id: conversationId || undefined,
        thread_root_id: threadRootId || undefined,
        question: question.trim(),
        options: filledOptions,
        allow_multiple: allowMultiple,
        ends_at: endsAt,
      });
      reset();
      onOpenChange(false);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not post poll.",
        tone: "error",
      });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) reset();
        onOpenChange(next);
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Create poll</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Field label="Question">
            <Input
              autoFocus
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
              maxLength={300}
              placeholder="Ask a question (formatting works here)"
            />
          </Field>

          <div className="flex flex-col gap-2">
            <Text size="meta" weight="medium" tone="bright">
              Answers (up to 10)
            </Text>
            {options.map((value, index) => (
              <div key={index} className="flex items-center gap-1.5">
                <Input
                  value={value}
                  aria-label={`Answer ${index + 1}`}
                  maxLength={120}
                  placeholder={`Answer ${index + 1}`}
                  onChange={(event) =>
                    setOptions((prev) =>
                      prev.map((item, idx) => (idx === index ? event.target.value : item)),
                    )
                  }
                />
                {options.length > 2 ? (
                  <IconButton
                    label={`Remove answer ${index + 1}`}
                    onClick={() => setOptions((prev) => prev.filter((_, idx) => idx !== index))}
                  >
                    <Trash2 />
                  </IconButton>
                ) : null}
              </div>
            ))}
            {options.length < 10 ? (
              <div>
                <Button
                  type="button"
                  variant="quiet"
                  icon={Plus}
                  onClick={() => setOptions((prev) => [...prev, ""])}
                >
                  Add answer
                </Button>
              </div>
            ) : null}
          </div>

          <div className="flex items-center justify-between gap-3 pt-1">
            <div className="flex flex-col">
              <Text size="control" tone="bright">
                Allow multiple choices
              </Text>
              <Text size="caption" tone="muted">
                Let people pick more than one answer
              </Text>
            </div>
            <Switch
              aria-label="Allow multiple choices"
              checked={allowMultiple}
              onCheckedChange={setAllowMultiple}
            />
          </div>

          <Field label="Duration">
            <OptionSelect
              value={durationHours}
              onValueChange={setDurationHours}
              options={[...durationOptions]}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={!canSubmit}
            onClick={() => void handleSubmit()}
          >
            Post poll
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
