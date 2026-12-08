import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  CopyButton,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Label,
  PaneLoading,
  Surface,
  Text,
  WordGrid,
} from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { accountAPI } from "@/features/account/api/api";
import { useUserStore } from "@/features/account/sessions/use_user_store";

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

const groupedSecret = (secret: string) => secret.match(/.{1,4}/g)?.join(" ") ?? secret;

const sixDigits = (code: string) => /^\d{6}$/.test(code.replace(/\s/g, ""));

function TurnOnDialog(props: { onClose(): void; onTurnedOn(): void }) {
  const [secret, setSecret] = useState("");
  const [startError, setStartError] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [backupCodes, setBackupCodes] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);

  const start = () => {
    setStartError("");
    accountAPI
      .startSecondFactor()
      .then((answer) => setSecret(answer.secret))
      .catch((reason) => setStartError(message(reason)));
  };
  useEffect(start, []);

  const confirm = async () => {
    setBusy(true);
    setError("");
    try {
      const answer = await accountAPI.confirmSecondFactor(code.replace(/\s/g, ""));
      setBackupCodes(answer.backup_codes);
      props.onTurnedOn();
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };

  const showingCodes = backupCodes.length > 0;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && showingCodes && !saved) return;
        if (!open) props.onClose();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{showingCodes ? "Backup codes" : "Turn on two-factor"}</DialogTitle>
        </DialogHeader>
        {showingCodes ? (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Each code signs you in once if you don&apos;t have your authenticator app. They show only once.
            </Text>
            <Surface tone="well" radius="lg" className="grid gap-3 p-4">
              <WordGrid words={backupCodes} />
              <div className="flex justify-end">
                <CopyButton value={backupCodes.join("\n")} label="Copy the codes" />
              </div>
            </Surface>
            <div className="flex items-center gap-2">
              <Checkbox id="backup-codes-saved" checked={saved} onCheckedChange={(next) => setSaved(next === true)} />
              <Label htmlFor="backup-codes-saved">I saved these codes somewhere safe</Label>
            </div>
          </DialogBody>
        ) : !secret ? (
          <DialogBody>
            <PaneLoading
              label="Two-factor"
              inline
              error={startError || undefined}
              onRetry={start}
            />
          </DialogBody>
        ) : (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Add this key to your authenticator app, then enter the 6-digit code it shows.
            </Text>
            <Surface tone="well" radius="lg" className="flex items-center justify-between gap-3 p-4">
              <Text size="body" tone="bright">
                {groupedSecret(secret)}
              </Text>
              <CopyButton value={secret} label="Copy the key" />
            </Surface>
            <Field label="Code" error={error}>
              <Input
                value={code}
                inputMode="numeric"
                autoComplete="one-time-code"
                onChange={(event) => setCode(event.target.value)}
              />
            </Field>
          </DialogBody>
        )}
        <DialogFooter>
          {showingCodes ? (
            <Button variant="primary" disabled={!saved} onClick={props.onClose}>
              Done
            </Button>
          ) : (
            <>
              <Button variant="quiet" onClick={props.onClose}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={busy || !secret || !sixDigits(code)}
                onClick={() => void confirm()}
              >
                Turn on
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function TurnOffDialog(props: { onClose(): void; onTurnedOff(): void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const turnOff = async () => {
    setBusy(true);
    setError("");
    try {
      await accountAPI.removeSecondFactor(code.trim());
      props.onTurnedOff();
      props.onClose();
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && props.onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Turn off two-factor?</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Text as="p" size="body" tone="muted" wrap className="m-0">
            Signing in will only ask for your password. Your backup codes stop working.
          </Text>
          <Field label="Code from your authenticator app, or a backup code" error={error}>
            <Input
              value={code}
              autoComplete="one-time-code"
              onChange={(event) => setCode(event.target.value)}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={props.onClose}>
            Cancel
          </Button>
          <Button variant="danger" disabled={busy || !code.trim()} onClick={() => void turnOff()}>
            Turn off
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TwoFactorSection() {
  const me = useUserStore((state) => state.me);
  const patchMe = useUserStore((state) => state.patchMe);
  const [open, setOpen] = useState<"on" | "off" | null>(null);

  if (!me) return <PaneLoading label="Two-factor" inline />;
  const on = Boolean(me.second_factor);
  return (
    <>
      <Row
        label="Two-factor"
        description={on ? "Signing in asks for a code from your authenticator app" : "Off"}
      >
        <Button variant="secondary" onClick={() => setOpen(on ? "off" : "on")}>
          {on ? "Turn off…" : "Turn on…"}
        </Button>
      </Row>
      {open === "on" ? (
        <TurnOnDialog onClose={() => setOpen(null)} onTurnedOn={() => patchMe({ second_factor: true })} />
      ) : null}
      {open === "off" ? (
        <TurnOffDialog onClose={() => setOpen(null)} onTurnedOff={() => patchMe({ second_factor: false })} />
      ) : null}
    </>
  );
}
