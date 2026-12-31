import { useState, type FormEvent } from "react";
import { X } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  IconButton,
  Input,
  RowGroupLabel,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { inviteTyped } from "@misty/work/spaces/invitations";
import { spacesAPI } from "@/features/spaces/api/api";
import type { Space } from "@/features/spaces/api/dto/entities";
import { spaceNavigationName } from "@misty/work/spaces/spaceLifecycle";
import { reloadSpaceInvitations } from "./spacePeople";

function splitBatchEntries(raw: string): string[] {
  return raw
    .split(/[\s,;]+/)
    .map((part) => part.trim())
    .filter(Boolean);
}

export function InviteDialog(props: {
  space: Space;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Invite to ${spaceNavigationName(props.space)}`}</DialogTitle>
        </DialogHeader>
        {props.open ? <InviteBody space={props.space} /> : null}
        <DialogFooter>
          <Button variant="primary" onClick={() => props.onOpenChange(false)}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function InviteBody({ space }: { space: Space }) {
  const [who, setWho] = useState("");
  const [queued, setQueued] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);

  const addToQueue = () => {
    const entries = splitBatchEntries(who);
    if (!entries.length) return;
    const seen = new Set(queued.map((item) => item.toLowerCase()));
    const next = [...queued];
    for (const entry of entries) {
      const key = entry.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        next.push(entry);
      }
    }
    setQueued(next);
    setWho("");
    setError("");
  };

  const send = async (event: FormEvent) => {
    event.preventDefault();
    if (sending) return;
    const pendingEntries = splitBatchEntries(who);
    const seen = new Set(queued.map((item) => item.toLowerCase()));
    const batch = [...queued];
    for (const entry of pendingEntries) {
      const key = entry.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        batch.push(entry);
      }
    }
    if (!batch.length) return;

    setSending(true);
    setError("");
    try {
      if (batch.length === 1 && queued.length === 0) {
        const { who: invited, invitation } = await inviteTyped(spacesAPI, space.id, who);
        setWho("");
        void reloadSpaceInvitations(space.id).catch(() => undefined);
        const link = invitation.link;
        notify({
          message: `Invitation sent to ${invited}`,
          action: link
            ? {
                label: "Copy link",
                onSelect: () => void navigator.clipboard?.writeText(link).catch(() => undefined),
              }
            : undefined,
        });
        return;
      }

      const failed: string[] = [];
      const errors: string[] = [];
      let sentCount = 0;
      let lastLink: string | undefined;
      for (const entry of batch) {
        try {
          const { invitation } = await inviteTyped(spacesAPI, space.id, entry);
          sentCount += 1;
          if (invitation.link) lastLink = invitation.link;
        } catch (cause) {
          failed.push(entry);
          errors.push(
            `${entry}: ${cause instanceof Error ? cause.message : "The invitation wasn't sent."}`,
          );
        }
      }
      setWho("");
      setQueued(failed);
      if (sentCount > 0) {
        void reloadSpaceInvitations(space.id).catch(() => undefined);
        notify({
          message:
            sentCount === 1
              ? "Invitation sent to 1 person"
              : `Invitations sent to ${sentCount} people`,
          action:
            sentCount === 1 && lastLink
              ? {
                  label: "Copy link",
                  onSelect: () =>
                    void navigator.clipboard?.writeText(lastLink!).catch(() => undefined),
                }
              : undefined,
        });
      }
      if (errors.length) setError(errors.join(" "));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The invitation wasn't sent. Try again.");
    } finally {
      setSending(false);
    }
  };

  const totalPending = queued.length + (who.trim() ? splitBatchEntries(who).length : 0);

  return (
    <DialogBody className="grid gap-4">
      <form className="grid gap-2" onSubmit={(event) => void send(event)}>
        <RowGroupLabel title="Email or username" />
        <div className="flex gap-2">
          <Input
            aria-label="Email or username"
            aria-describedby={error ? "invite-error" : undefined}
            aria-invalid={error ? true : undefined}
            autoComplete="off"
            placeholder="name@example.com or username"
            className="min-w-0 flex-1"
            value={who}
            onChange={(event) => {
              setWho(event.target.value);
              setError("");
            }}
          />
          <Button variant="secondary" disabled={sending || !who.trim()} onClick={addToQueue}>
            Add
          </Button>
          <Button type="submit" disabled={sending || totalPending === 0}>
            {queued.length > 0 ? `Send (${totalPending})` : "Send"}
          </Button>
        </div>
        {queued.length ? (
          <ul className="flex flex-wrap gap-1.5" aria-label="Queued invitations">
            {queued.map((entry) => (
              <li key={entry}>
                <Surface
                  tone="card"
                  edge="hairline"
                  radius="md"
                  className="inline-flex items-center gap-1 py-0.5 pr-0.5 pl-2"
                >
                  <Text size="meta">{entry}</Text>
                  <IconButton
                    size="sm"
                    variant="quiet"
                    disabled={sending}
                    label={`Remove ${entry}`}
                    onClick={() => setQueued((now) => now.filter((item) => item !== entry))}
                  >
                    <X />
                  </IconButton>
                </Surface>
              </li>
            ))}
          </ul>
        ) : null}
        <FieldError id="invite-error" message={error || undefined} />
      </form>
    </DialogBody>
  );
}
