import { useState } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
} from "@misty-ui/desktop";
import { accountExtras, type ServiceInfo } from "@misty/workflows";
import {
  askHost,
  attempt,
  type Account,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";

/** Connects an account of a service, or puts a new key in one. What is typed is sealed on this computer. */
export function AccountDialog({
  service,
  account,
  onDone,
  onClose,
}: {
  service: ServiceInfo;
  account?: Account;
  onDone?(id: string): void;
  onClose(): void;
}) {
  const [name, setName] = useState(account?.name ?? service.name);
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const fields = [...(service.account ?? []), ...(accountExtras[service.type] ?? [])];
  const ready =
    Boolean(name.trim()) &&
    (Boolean(account) || fields.every((field) => field.optional || values[field.id]?.trim()));

  const save = async () => {
    setBusy(true);
    const made = await attempt(() =>
      askHost<{ id: string }>("account.save", {
        id: account?.id,
        service: service.type,
        name,
        values,
        secret: fields.filter((field) => field.secret).map((field) => field.id),
      }),
    );
    setBusy(false);
    if (!made) return;
    onDone?.(made.id);
    onClose();
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            if (ready && !busy) void save();
          }}
        >
          <DialogHeader>
            <DialogTitle>{account ? account.name : `Connect ${service.name}`}</DialogTitle>
            <DialogDescription>
              {service.expires
                ? "It is sealed on this computer. These sign-ins run out by themselves, so you will have to put in a new one now and then."
                : "It is sealed on this computer and never leaves it, except to sign in."}
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col gap-3">
            <Field label="Name">
              <Input value={name} onChange={(event) => setName(event.target.value)} />
            </Field>
            {fields.map((field) => (
              <Field key={field.id} label={field.label}>
                <Input
                  type={field.secret ? "password" : "text"}
                  autoComplete="off"
                  placeholder={
                    account ? "Leave it empty to keep it" : field.optional ? "Optional" : undefined
                  }
                  value={values[field.id] ?? ""}
                  onChange={(event) =>
                    setValues((now) => ({ ...now, [field.id]: event.target.value }))
                  }
                />
              </Field>
            ))}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!ready || busy}>
              {account ? "Save" : "Connect"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
