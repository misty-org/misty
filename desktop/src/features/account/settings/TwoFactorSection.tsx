import { useState } from "react";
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
  FieldError,
  Input,
  Label,
  PaneLoading,
  QrCode,
  Surface,
  Text,
  WordGrid,
  notify,
} from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { accountAPI } from "@/features/account/api/api";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import { errorText } from "@/shared/lib/format";
import { useSessionsStore } from "./sessionsStore";

const groupedSecret = (secret: string) => secret.match(/.{1,4}/g)?.join(" ") ?? secret;
const sixDigits = (code: string) => /^\d{6}$/.test(code.replace(/\s/g, ""));

function BackupCodes(props: {
  codes: string[];
  saved: boolean;
  onSavedChange(saved: boolean): void;
}) {
  return (
    <DialogBody className="grid gap-4">
      <Text as="p" size="body" tone="muted" wrap className="m-0">
        Each code signs you in once if you don&apos;t have your authenticator app. They show only
        once.
      </Text>
      <Surface tone="well" radius="lg" className="grid gap-3 p-4">
        <WordGrid words={props.codes} />
        <div className="flex justify-end">
          <CopyButton value={props.codes.join("\n")} label="Copy the codes" />
        </div>
      </Surface>
      <div className="flex items-center gap-2">
        <Checkbox
          id="backup-codes-saved"
          checked={props.saved}
          onCheckedChange={(next) => props.onSavedChange(next === true)}
        />
        <Label htmlFor="backup-codes-saved">I saved these codes somewhere safe</Label>
      </div>
    </DialogBody>
  );
}

function TurnOnDialog(props: { onClose(): void; onTurnedOn(): void }) {
  const [password, setPassword] = useState("");
  const [secret, setSecret] = useState("");
  const [uri, setUri] = useState("");
  const [startError, setStartError] = useState("");
  const [starting, setStarting] = useState(false);
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [backupCodes, setBackupCodes] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);

  const start = async () => {
    if (!password.trim()) {
      setStartError("Enter your current password to continue.");
      return;
    }
    setStarting(true);
    setStartError("");
    try {
      const answer = await accountAPI.startSecondFactor(password);
      setUri(answer.uri);
      setSecret(answer.secret);
    } catch (reason) {
      setStartError(errorText(reason));
    } finally {
      setStarting(false);
    }
  };

  const confirm = async () => {
    setBusy(true);
    setError("");
    try {
      const answer = await accountAPI.confirmSecondFactor(code.replace(/\s/g, ""));
      setBackupCodes(answer.backup_codes);
      props.onTurnedOn();
      void useSessionsStore.getState().load();
      if (answer.signed_out)
        notify({
          message:
            answer.signed_out === 1
              ? "1 other session was signed out. It needs your code to sign in again."
              : `${answer.signed_out} other sessions were signed out. They need your code to sign in again.`,
        });
    } catch (reason) {
      setError(errorText(reason));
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
          <BackupCodes codes={backupCodes} saved={saved} onSavedChange={setSaved} />
        ) : !secret ? (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Re-enter your current password before setting up two-factor authentication.
            </Text>
            <Field label="Current password" error={startError}>
              <Input
                type="password"
                autoComplete="current-password"
                value={password}
                disabled={starting}
                onChange={(event) => {
                  setPassword(event.target.value);
                  setStartError("");
                }}
              />
            </Field>
          </DialogBody>
        ) : (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Scan this with your authenticator app, or add the key by hand, then enter the 6-digit
              code it shows.
            </Text>
            {uri ? (
              <div className="flex justify-center">
                <QrCode value={uri} label="Scan with your authenticator app" />
              </div>
            ) : null}
            <Surface
              tone="well"
              radius="lg"
              className="flex items-center justify-between gap-3 p-4"
            >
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
          ) : !secret ? (
            <>
              <Button variant="quiet" disabled={starting} onClick={props.onClose}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={starting || !password.trim()}
                onClick={() => void start()}
              >
                Continue
              </Button>
            </>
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

function NewCodesDialog(props: { onClose(): void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [codes, setCodes] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);

  const make = async () => {
    setBusy(true);
    setError("");
    try {
      setCodes((await accountAPI.regenerateBackupCodes(code.trim())).backup_codes);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const showingCodes = codes.length > 0;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (open || (showingCodes && !saved)) return;
        props.onClose();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{showingCodes ? "Backup codes" : "Make new backup codes?"}</DialogTitle>
        </DialogHeader>
        {showingCodes ? (
          <BackupCodes codes={codes} saved={saved} onSavedChange={setSaved} />
        ) : (
          <DialogBody className="grid gap-4">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Your old backup codes stop working.
            </Text>
            <Field label="Code from your authenticator app, or a backup code" error={error}>
              <Input
                value={code}
                autoComplete="one-time-code"
                onChange={(event) => {
                  setCode(event.target.value);
                  setError("");
                }}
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
              <Button variant="primary" disabled={busy || !code.trim()} onClick={() => void make()}>
                Make codes
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function TurnOffDialog(props: { onClose(): void; onTurnedOff(): void }) {
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const turnOff = async () => {
    setBusy(true);
    setError("");
    try {
      await accountAPI.removeSecondFactor(code.trim(), password);
      props.onTurnedOff();
      props.onClose();
    } catch (reason) {
      setError(errorText(reason));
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
          <Field label="Current password">
            <Input
              type="password"
              autoComplete="current-password"
              value={password}
              disabled={busy}
              onChange={(event) => {
                setPassword(event.target.value);
                setError("");
              }}
            />
          </Field>
          <Field label="Code from your authenticator app, or a backup code">
            <Input
              value={code}
              autoComplete="one-time-code"
              disabled={busy}
              onChange={(event) => {
                setCode(event.target.value);
                setError("");
              }}
            />
          </Field>
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={props.onClose}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={busy || !password.trim() || !code.trim()}
            onClick={() => void turnOff()}
          >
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
  const [open, setOpen] = useState<"on" | "off" | "codes" | null>(null);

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
      {on ? (
        <Row
          label="Backup codes"
          description="Each signs you in once without your authenticator app"
        >
          <Button variant="secondary" onClick={() => setOpen("codes")}>
            Make new codes…
          </Button>
        </Row>
      ) : null}
      {open === "codes" ? <NewCodesDialog onClose={() => setOpen(null)} /> : null}
      {open === "on" ? (
        <TurnOnDialog
          onClose={() => setOpen(null)}
          onTurnedOn={() => patchMe({ second_factor: true })}
        />
      ) : null}
      {open === "off" ? (
        <TurnOffDialog
          onClose={() => setOpen(null)}
          onTurnedOff={() => patchMe({ second_factor: false })}
        />
      ) : null}
    </>
  );
}
