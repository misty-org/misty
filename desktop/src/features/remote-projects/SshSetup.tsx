import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { installSshProjectHost, type RemoteTargetHealth } from "./remoteProjectTransport";

/** Whether Misty has to be set up or updated on this server before anything opens there. */
export const needsSshSetup = ({ sshProbe }: RemoteTargetHealth): boolean =>
  Boolean(sshProbe?.reachable && (!sshProbe.hostInstalled || sshProbe.outdated));

/** Says that Misty is missing or old on a server, and sets it up once the person agrees. */
export function SshSetup({ health }: { health: RemoteTargetHealth }) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const probe = health.sshProbe;
  if (!probe || !needsSshSetup(health)) return null;
  const update = probe.hostInstalled;

  const install = async () => {
    setBusy(true);
    try {
      const result = await installSshProjectHost(probe.remote);
      notify({ tone: result.running ? undefined : "error", message: result.message });
      setAsking(false);
    } catch (error) {
      notify({ tone: "error", message: error instanceof Error ? error.message : String(error) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div data-slot="ssh-setup" className="flex min-w-0 flex-1 items-center justify-between gap-2">
      <Text size="meta" tone="muted" wrap>
        {probe.canInstall
          ? update
            ? `${probe.remote} has another version of Misty. Update it to open projects there.`
            : `Set up Misty on ${probe.remote} to open projects there.`
          : (probe.error ?? `Misty can’t run on ${probe.remote}.`)}
      </Text>
      {probe.canInstall ? (
        <Button size="sm" variant="primary" onClick={() => setAsking(true)}>
          {update ? "Update…" : "Set up…"}
        </Button>
      ) : (
        <Button size="sm" variant="quiet" onClick={() => void health.recheck()}>
          Check again
        </Button>
      )}
      <Dialog open={asking} onOpenChange={(open) => !busy && setAsking(open)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {update ? `Update Misty on ${probe.remote}?` : `Set up Misty on ${probe.remote}?`}
            </DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <Text size="control" wrap>
              {update
                ? "Misty restarts on this server. Terminals and agents it runs there will stop."
                : `Misty copies its program to ${probe.target} over your own SSH connection and starts it. It opens only the folders you choose.`}
            </Text>
            <Surface tone="well" radius="md" className="px-3 py-2">
              <Text size="meta" tone="muted" wrap>
                {probe.installSummary}
              </Text>
            </Surface>
            {busy && <PaneLoading inline label={`Setting up Misty on ${probe.remote}`} />}
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={busy} onClick={() => setAsking(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => void install()}>
              {update ? "Update" : "Set up"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
