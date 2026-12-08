import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  Field,
  Input,
  PaneLoading,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { openDeviceApproval } from "@/features/account/devices/device_approval_store";
import { NewRecoveryKeyDialog, RestoreRecoveryDialog } from "@/features/account/devices/RecoveryKey";

interface Computer {
  id: string;
  name: string;
  platform: string;
  confirmed: boolean;
  current: boolean;
  code: string | null;
}

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function ConfirmComputerDialog(props: { computer: Computer | null; onClose(): void; onConfirmed(): void }) {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const confirm = async () => {
    if (!props.computer) return;
    setBusy(true);
    setError("");
    try {
      await invoke("device_trust_confirm", { deviceId: props.computer.id, code });
      setCode("");
      props.onConfirmed();
      props.onClose();
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open={Boolean(props.computer)}
      onOpenChange={(open) => {
        if (!open) {
          setCode("");
          setError("");
          props.onClose();
        }
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Confirm {props.computer?.name || "this computer"}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Field label="The code in that computer's Settings › Profile" error={error}>
            <Input
              value={code}
              inputMode="numeric"
              autoComplete="off"
              onChange={(event) => setCode(event.target.value)}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={props.onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || code.replace(/\D/g, "").length !== 25}
            onClick={() => void confirm()}
          >
            Confirm
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ComputersSection() {
  const [computers, setComputers] = useState<Computer[] | null>(null);
  const [error, setError] = useState("");
  const [confirming, setConfirming] = useState<Computer | null>(null);
  const [restoring, setRestoring] = useState(false);
  const [making, setMaking] = useState(false);
  const load = useCallback(() => {
    setError("");
    invoke<Computer[]>("device_trust_status")
      .then(setComputers)
      .catch((reason) => setError(message(reason)));
  }, []);
  useEffect(load, [load]);

  if (!computers && error)
    return <ErrorState inline title="Computers couldn't load" line={error} action={{ label: "Try again", onClick: load }} />;
  if (!computers) return <PaneLoading label="Computers" inline />;
  const sorted = [...computers].sort((a, b) => Number(b.current) - Number(a.current));
  return (
    <>
      {sorted.map((computer) => (
        <Row
          key={computer.id}
          label={computer.name || computer.platform || "Computer"}
          description={
            computer.current
              ? computer.confirmed
                ? "This computer"
                : `This computer, not confirmed yet. Its code is ${computer.code ?? ""}`
              : computer.confirmed
                ? computer.platform || undefined
                : "Not confirmed yet: it can't read your Projects"
          }
        >
          {computer.current && !computer.confirmed ? (
            <Button variant="secondary" onClick={() => setRestoring(true)}>
              Use recovery key…
            </Button>
          ) : !computer.current && !computer.confirmed ? (
            <Button variant="secondary" onClick={() => setConfirming(computer)}>
              Confirm…
            </Button>
          ) : null}
        </Row>
      ))}
      <Row label="Recovery key" description="Unlocks your Projects if every computer is lost">
        <Button variant="secondary" onClick={() => setMaking(true)}>
          Make a new key…
        </Button>
      </Row>
      <Row label="Sign in a device" description="Approve a computer running misty login">
        <Button variant="secondary" onClick={() => openDeviceApproval()}>
          Enter code
        </Button>
      </Row>
      <ConfirmComputerDialog computer={confirming} onClose={() => setConfirming(null)} onConfirmed={load} />
      <RestoreRecoveryDialog open={restoring} onOpenChange={setRestoring} onRestored={load} />
      <NewRecoveryKeyDialog open={making} onOpenChange={setMaking} />
    </>
  );
}
