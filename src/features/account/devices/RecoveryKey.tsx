import { useEffect, useState } from "react";
import { create } from "zustand";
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
  FieldError,
  Label,
  Surface,
  Text,
  Textarea,
  WordGrid,
} from "@misty/ui";
import { invoke } from "@/native/invoke";

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export const recoveryKeyAPI = {
  create: () => invoke<string>("recovery_key_create"),
  restore: (words: string) => invoke<number>("recovery_key_restore", { words }),
  confirmFirstDevice: () => invoke<void>("device_trust_confirm", { deviceId: null, code: null }),
};

export function RecoveryWords({ words }: { words: string }) {
  const list = words.trim().split(/\s+/);
  return (
    <Surface tone="well" radius="lg" className="grid gap-3 p-4">
      <WordGrid words={list} />
      <div className="flex justify-end">
        <CopyButton value={list.join(" ")} label="Copy the words" />
      </div>
    </Surface>
  );
}

function MakeKey(props: { onMade(words: string): void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const make = async () => {
    setBusy(true);
    setError("");
    try {
      props.onMade(await recoveryKeyAPI.create());
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="grid gap-2">
      <div>
        <Button variant="primary" disabled={busy} onClick={() => void make()}>
          Make my recovery key
        </Button>
      </div>
      <FieldError message={error} />
    </div>
  );
}

export function NewRecoveryKeyDialog(props: { open: boolean; onOpenChange(open: boolean): void }) {
  const [words, setWords] = useState("");
  const [saved, setSaved] = useState(false);
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open && words && !saved) return;
        if (!open) {
          setWords("");
          setSaved(false);
        }
        props.onOpenChange(open);
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Recovery key</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Text as="p" size="body" tone="muted" wrap className="m-0">
            These 24 words unlock your Projects on a new computer when every other one is lost. They show only
            once, and making a new key stops the old one working.
          </Text>
          {words ? <RecoveryWords words={words} /> : <MakeKey onMade={setWords} />}
          {words ? (
            <div className="flex items-center gap-2">
              <Checkbox id="recovery-saved" checked={saved} onCheckedChange={(next) => setSaved(next === true)} />
              <Label htmlFor="recovery-saved">I saved these words somewhere safe</Label>
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button
            variant="primary"
            disabled={Boolean(words) && !saved}
            onClick={() => {
              setWords("");
              setSaved(false);
              props.onOpenChange(false);
            }}
          >
            {words ? "Done" : "Cancel"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function RestoreRecoveryDialog(props: { open: boolean; onOpenChange(open: boolean): void; onRestored(): void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const restore = async () => {
    setBusy(true);
    setError("");
    try {
      await recoveryKeyAPI.restore(text);
      setText("");
      props.onRestored();
      props.onOpenChange(false);
    } catch (reason) {
      setError(message(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Use recovery key</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <Textarea
            aria-label="Your 24 words"
            rows={4}
            value={text}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => setText(event.target.value)}
          />
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={() => props.onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy || text.trim().split(/\s+/).length !== 24} onClick={() => void restore()}>
            Confirm this computer
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

const useRecoveryStep = create<{ done: boolean; finish(): void }>((set) => ({
  done: false,
  finish: () => set({ done: true }),
}));

export function useRecoveryStepDone() {
  return useRecoveryStep((state) => state.done);
}

export function RecoveryKeyStep() {
  const finish = useRecoveryStep((state) => state.finish);
  const [words, setWords] = useState("");
  const [saved, setSaved] = useState(false);
  const [skipping, setSkipping] = useState(false);
  useEffect(() => {
    void recoveryKeyAPI.confirmFirstDevice().catch(() => undefined);
  }, []);
  return (
    <div className="flex flex-col gap-3">
      <Text as="p" size="body" tone="muted" wrap className="m-0">
        Your Projects are encrypted so only their members' computers can read them. These 24 words unlock them
        again if you ever lose every computer you use Misty on. They show only once.
      </Text>
      {words ? <RecoveryWords words={words} /> : <MakeKey onMade={setWords} />}
      {words ? (
        <div className="flex items-center gap-2">
          <Checkbox
            id="recovery-step-saved"
            checked={saved}
            onCheckedChange={(next) => {
              setSaved(next === true);
              if (next === true) finish();
            }}
          />
          <Label htmlFor="recovery-step-saved">I saved these words somewhere safe</Label>
        </div>
      ) : (
        <div>
          <Button variant="quiet" onClick={() => setSkipping(true)}>
            Skip
          </Button>
        </div>
      )}
      <Dialog open={skipping} onOpenChange={setSkipping}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Skip the recovery key?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Without it, a Project whose every computer is lost can't be read again, by you or anyone. You can
              make one later in Settings › Computers.
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" onClick={() => setSkipping(false)}>
              Cancel
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                setSkipping(false);
                finish();
              }}
            >
              Skip
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
