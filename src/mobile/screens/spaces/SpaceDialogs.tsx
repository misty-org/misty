import { useState, type FormEvent } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  RowGroupLabel,
  Text,
  notify,
} from "@misty/ui";
import {
  inviteToken,
  refreshSpaceResource,
  spaceNavigationName,
  spacesAPI,
  useSpacesStore,
  type Space,
  type SpaceConversation,
} from "@/features/spaces";
import { openMobilePlace, useMobileNavigation } from "@/mobile/shell/mobile_navigation";

export function JoinWithInviteDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [link, setLink] = useState("");
  const [error, setError] = useState("");

  const join = (event?: FormEvent) => {
    event?.preventDefault();
    const token = inviteToken(link);
    if (!token) {
      setError("That isn’t an invite link.");
      return;
    }
    onOpenChange(false);
    setLink("");
    setError("");
    openMobilePlace({ kind: "invite", token }, true);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next);
        if (!next) setError("");
      }}
    >
      <DialogContent>
        <form onSubmit={join} className="contents">
          <DialogHeader>
            <DialogTitle>Join with an invite</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Field label="Invite link" error={error || undefined}>
              <Input
                autoFocus
                value={link}
                placeholder="misty://open/invite/…"
                onChange={(event) => {
                  setLink(event.target.value);
                  setError("");
                }}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" size="lg" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button variant="primary" size="lg" type="submit" disabled={!link.trim()}>
              Join
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function looksLikeEmail(value: string): boolean {
  return /^[^\s@]+@[^\s@]+$/.test(value);
}

export function SpaceInviteDialog({
  space,
  open,
  onOpenChange,
}: {
  space: Space;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [who, setWho] = useState("");
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);

  const send = async (event: FormEvent) => {
    event.preventDefault();
    const typed = who.trim();
    if (!typed || sending) return;
    const email = looksLikeEmail(typed);
    const username = typed.replace(/^@/, "");
    setSending(true);
    setError("");
    try {
      const invite = email
        ? await spacesAPI.invite(space.id, typed)
        : await spacesAPI.inviteByUsername(space.id, username);
      setWho("");
      void refreshSpaceResource(`/spaces/${encodeURIComponent(space.id)}/invitations`, () =>
        spacesAPI.pendingInvitations(space.id).then((result) => result.invitations),
      ).catch(() => undefined);
      const link = invite.link;
      notify({
        message: `Invitation sent to ${email ? typed : username}`,
        action: link
          ? {
              label: "Copy link",
              onSelect: () => void navigator.clipboard?.writeText(link).catch(() => undefined),
            }
          : undefined,
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The invitation wasn’t sent. Try again.");
    } finally {
      setSending(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next);
        if (!next) {
          setWho("");
          setError("");
        }
      }}
    >
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Invite to ${spaceNavigationName(space)}`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <form className="grid gap-1.5" onSubmit={(event) => void send(event)}>
            <RowGroupLabel title="Email or username" />
            <div className="flex gap-2">
              <Input
                aria-label="Email or username"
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
            <FieldError message={error || undefined} />
          </form>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" size="lg" onClick={() => onOpenChange(false)}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function LeaveSpaceConfirmDialog({
  space,
  open,
  onOpenChange,
}: {
  space: Space;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const leaveSpace = useSpacesStore((state) => state.leaveSpace);

  const close = () => {
    if (busy) return;
    setError("");
    onOpenChange(false);
  };

  const submit = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await leaveSpace(space.id, () => {
        onOpenChange(false);
        const fallback = useSpacesStore.getState().spaces.find((item) => item.id !== space.id);
        if (fallback) useMobileNavigation.getState().setActiveSpace(fallback.id);
        else openMobilePlace({ kind: "spaces" });
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn’t leave this Space. Try again.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Leave ${spaceNavigationName(space)}?`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <Text as="p" size="control" tone="muted" wrap>
            Your single agent channels, private notes and files in it are deleted, and your direct
            chats there end, left with the other person. Someone has to invite you to come back.
          </Text>
          <FieldError message={error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="danger" size="lg" disabled={busy} onClick={() => void submit()}>
            Leave
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ShareSingleChannelDialog({
  spaceId,
  conversation,
  open,
  onOpenChange,
  onShared,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onShared: (conversation: SpaceConversation) => void;
}) {
  const [sharing, setSharing] = useState(false);
  const [error, setError] = useState("");

  const close = () => {
    if (sharing) return;
    setError("");
    onOpenChange(false);
  };

  const share = async () => {
    if (sharing) return;
    setSharing(true);
    setError("");
    try {
      const updated = await spacesAPI.shareWithSpace(spaceId, conversation.id);
      onShared(updated);
      onOpenChange(false);
      notify({ message: `Shared ${updated.title} with the Space.` });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Couldn’t share this channel. Try again.");
    } finally {
      setSharing(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Share ${conversation.title}?`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <Text as="p" size="control" tone="muted" wrap>
            Everyone who can see {conversation.title} will read its whole history, every thread.
            This can’t be undone.
          </Text>
          <FieldError message={error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={sharing} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" disabled={sharing} onClick={() => void share()}>
            Share with the Space
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
