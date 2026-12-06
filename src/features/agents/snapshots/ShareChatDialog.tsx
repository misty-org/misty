import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  PaneLoading,
  notify,
} from "@misty/ui";
import { SnapshotMessages } from "./SnapshotMessages";
import { snapshotsAPI, type SnapshotPreview } from "./snapshots_api";

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function ShareChatBody({
  conversationId,
  agentName,
  onClose,
}: {
  conversationId: string;
  agentName: string;
  onClose(): void;
}) {
  const [preview, setPreview] = useState<SnapshotPreview>();
  const [loadError, setLoadError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    snapshotsAPI
      .preview(conversationId, agentName)
      .then((found) => live && setPreview(found))
      .catch((reason) => live && setLoadError(message(reason)));
    return () => {
      live = false;
    };
  }, [conversationId, agentName, attempt]);
  const share = async () => {
    if (!preview) return;
    setBusy(true);
    setError("");
    try {
      await snapshotsAPI.share(preview.token);
      notify({ message: "Chat shared in the project" });
      onClose();
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <DialogHeader>
        <DialogTitle>Share in the project</DialogTitle>
      </DialogHeader>
      <DialogBody>
        {preview ? (
          <SnapshotMessages head={preview.head} messages={preview.messages} />
        ) : (
          <PaneLoading
            label="Preparing the chat to share"
            what="the chat"
            error={loadError || null}
            onRetry={() => {
              setLoadError("");
              setAttempt((count) => count + 1);
            }}
          />
        )}
      </DialogBody>
      <DialogFooter start={<FieldError message={error} />}>
        <Button variant="quiet" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="primary" disabled={!preview || busy} onClick={() => void share()}>
          Share
        </Button>
      </DialogFooter>
    </>
  );
}

export function ShareChatDialog({
  open,
  conversationId,
  agentName,
  onClose,
}: {
  open: boolean;
  conversationId: string;
  agentName: string;
  onClose(): void;
}) {
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      {open ? (
        <DialogContent size="lg" tone="page" layout="scroll" aria-describedby={undefined}>
          <ShareChatBody conversationId={conversationId} agentName={agentName} onClose={onClose} />
        </DialogContent>
      ) : null}
    </Dialog>
  );
}
