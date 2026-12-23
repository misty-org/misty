import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import {
  installSshProjectHost,
  type RemoteTargetHealth,
} from "./remote_project_transport";
import type { ProjectTarget } from "./project_access";

/**
 * Quiet status strip for remote Misty computers and SSH servers:
 * - Shows an offline safety notice when a remote computer goes offline (typing stays local,
 *   saving waits, nothing moves to another computer).
 * - Offers explicit user-confirmed installation of `misty-agents` when an SSH Linux server does
 *   not have Misty's background program installed yet.
 */
export function EditorRemoteBanner({
  target,
  health,
  waitingDraftCount,
  onRetrySaves,
}: {
  target?: ProjectTarget;
  health: RemoteTargetHealth;
  waitingDraftCount: number;
  onRetrySaves(): void;
}) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [installing, setInstalling] = useState(false);

  if (!target || !health.isRemote) return null;

  const needsSshInstall =
    target.kind === "ssh" &&
    health.sshProbe &&
    health.sshProbe.reachable &&
    !health.sshProbe.hostInstalled;

  const handleInstall = async () => {
    if (target.kind !== "ssh") return;
    setInstalling(true);
    try {
      const result = await installSshProjectHost(target.remote);
      notify({
        tone: result.running ? undefined : "error",
        message: result.message,
      });
      await health.recheck();
      setConfirmOpen(false);
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setInstalling(false);
    }
  };

  if (needsSshInstall && health.sshProbe) {
    return (
      <>
        <Surface
          tone="card"
          edge="hairline"
          data-slot="editor-ssh-install-banner"
          className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
        >
          <Text size="meta" tone="muted" wrap>
            {health.label} ({health.sshProbe.os ?? "Server"} {health.sshProbe.arch ?? ""}) doesn’t
            have Misty’s background program installed yet.
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" variant="quiet" onClick={() => void health.recheck()}>
              Recheck
            </Button>
            {health.sshProbe.canInstall ? (
              <Button size="sm" variant="primary" onClick={() => setConfirmOpen(true)}>
                Install Misty host…
              </Button>
            ) : null}
          </div>
        </Surface>
        <Dialog open={confirmOpen} onOpenChange={(open) => !installing && setConfirmOpen(open)}>
          <DialogHeader>
            <DialogTitle>Install misty-agents on {health.label}?</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <Text size="control" wrap>
              Misty will connect over SSH to {health.sshProbe.target} (
              {health.sshProbe.os} {health.sshProbe.arch}) and install its background host so files,
              Git, terminals, agents, and language servers run directly on that server.
            </Text>
            <Surface tone="well" radius="md" className="px-3 py-2">
              <Text size="meta" tone="muted" wrap>
                {health.sshProbe.installSummary}
              </Text>
            </Surface>
            <Text size="meta" tone="muted" wrap>
              Nothing is installed or modified on this server until you confirm.
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={installing} onClick={() => setConfirmOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={installing} onClick={() => void handleInstall()}>
              Install and start
            </Button>
          </DialogFooter>
        </Dialog>
      </>
    );
  }

  if (!health.online) {
    const waitingText =
      waitingDraftCount > 0
        ? ` ${waitingDraftCount} unsaved ${waitingDraftCount === 1 ? "file is" : "files are"} waiting to save.`
        : "";
    return (
      <Surface
        tone="card"
        edge="hairline"
        data-slot="editor-remote-offline-banner"
        className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
      >
        <Text size="meta" tone="muted" wrap>
          {health.label} is offline. Typing stays safe on this computer and work stays on{" "}
          {health.label} without moving to another computer.{waitingText}
        </Text>
        <div className="flex shrink-0 items-center gap-1.5">
          {waitingDraftCount > 0 ? (
            <Button size="sm" variant="secondary" onClick={onRetrySaves}>
              Retry saves
            </Button>
          ) : null}
          <Button size="sm" variant="primary" onClick={() => void health.recheck()}>
            Check connection
          </Button>
        </div>
      </Surface>
    );
  }

  return null;
}
