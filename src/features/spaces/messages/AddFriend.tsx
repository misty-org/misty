import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Text,
} from "@misty/ui";
import { socialAPI } from "./social_api";
import { refreshDirectory } from "./social_directory";

export function AddFriend({
  close,
  sent,
  messaging,
}: {
  close: () => void;
  sent: () => void;
  messaging: boolean;
}) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  const ready = !busy && !!name.trim().replace(/^@/, "");
  async function send() {
    if (!ready) return;
    setBusy(true);
    setError(false);
    try {
      await socialAPI.requestFriend(name);
      await refreshDirectory();
      sent();
    } catch {
      setError(true);
      setBusy(false);
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) close();
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{messaging ? "Start message" : "Add friend"}</DialogTitle>
          {messaging && (
            <DialogDescription>
              Add a friend to start a conversation. You can message them once they accept your
              request.
            </DialogDescription>
          )}
        </DialogHeader>
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void send();
          }}
        >
          <DialogBody>
            <Input
              autoFocus
              disabled={busy}
              value={name}
              placeholder="@username"
              aria-label="Friend’s username"
              onChange={(event) => {
                setName(event.target.value);
                setError(false);
              }}
            />
            {error && (
              <Text role="alert" tone="danger" wrap>
                Couldn’t send the request. Check the username and try again.
              </Text>
            )}
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="quiet" disabled={busy} onClick={close}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!ready}>
              Send request
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
