import { useState, type FormEvent } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  Input,
  RowGroupLabel,
  notify,
} from "@misty/ui";
import { inviteTyped } from "@misty/work/spaces/invitations";
import { spacesAPI } from "@/features/spaces/api/api";
import type { Space } from "@/features/spaces/api/dto/entities";
import { spaceNavigationName } from "@misty/work/spaces/space_lifecycle";
import { reloadSpaceInvitations } from "./space_people";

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
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);

  const send = async (event: FormEvent) => {
    event.preventDefault();
    if (!who.trim() || sending) return;
    setSending(true);
    setError("");
    try {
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
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The invitation wasn't sent. Try again.");
    } finally {
      setSending(false);
    }
  };

  return (
    <DialogBody className="grid gap-4">
      <form className="grid gap-1.5" onSubmit={(event) => void send(event)}>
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
          <Button type="submit" disabled={sending || !who.trim()}>
            Send
          </Button>
        </div>
        <FieldError id="invite-error" message={error || undefined} />
      </form>
    </DialogBody>
  );
}
