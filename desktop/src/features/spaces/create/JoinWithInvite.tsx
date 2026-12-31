import { useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  InlineLink,
  Input,
} from "@misty-ui/desktop";
import { inviteToken } from "@misty/work/spaces/inviteToken";

export function JoinWithInvite({
  inline = false,
  onJoin,
}: {
  /** A link inside a line of text instead of a button. */
  inline?: boolean;
  onJoin?: () => void;
} = {}) {
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [link, setLink] = useState("");
  const [error, setError] = useState("");
  const join = () => {
    const token = inviteToken(link);
    if (!token) return setError("That isn't an invite link.");
    setOpen(false);
    setLink("");
    onJoin?.();
    void navigate(`/invite/${encodeURIComponent(token)}`);
  };
  return (
    <>
      {inline ? (
        <InlineLink onClick={() => setOpen(true)}>Join with an invite</InlineLink>
      ) : (
        <Button variant="quiet" onClick={() => setOpen(true)}>
          Join with an invite
        </Button>
      )}
      <Dialog
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          setError("");
        }}
      >
        <DialogContent size="sm">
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
                onKeyDown={(event) => {
                  if (event.key === "Enter") join();
                }}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={!link.trim()} onClick={join}>
              Join
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
