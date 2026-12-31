// Adapted to Misty's device-code protocol. Only the signed-in approver chooses access.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  notify,
  PaneLoading,
  PropertyList,
} from "@misty-ui/desktop";
import type { DeviceConfirmationRequest } from "@misty/work/devices/deviceTrustTypes";
import { APIRequestError } from "@/api/client/errors";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentAPIBase, useServerChoice } from "@/api/deployment/serverChoice";
import { deviceTrustAPI } from "@/features/account/api/deviceTrust";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import { DeviceConfirmationDialog } from "@/features/account/settings/DeviceConfirmationDialog";
import { serverHost } from "@/features/account/setup/serverAddress";
import { closeDeviceApproval, useDeviceApprovalStore } from "./deviceApprovalStore";
import { deviceCodePlaceholder, formatDeviceCode, isDeviceCode } from "./deviceCode";
import { deviceSignInAPI, type DeviceSignInRequest } from "./deviceSignInApi";

type Step =
  | { kind: "entry" }
  | { kind: "lookup"; code: string }
  | { kind: "confirm"; code: string; device: DeviceSignInRequest }
  | { kind: "trust"; code: string; confirmation: DeviceConfirmationRequest };

const unknownCode = (error: unknown) =>
  error instanceof APIRequestError &&
  error.status >= 400 &&
  error.status < 500 &&
  error.status !== 429;

/** The device that signed in and shows a code to be confirmed with, the newest if there are more. */
async function deviceToConfirm(): Promise<DeviceConfirmationRequest | undefined> {
  const waiting = (await deviceTrustAPI.listConfirmations()).filter(
    (item) => item.state === "pending" && Date.parse(item.expires_at) > Date.now(),
  );
  return waiting.sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at))[0];
}

function lookupFailure(error: unknown): string {
  if (unknownCode(error)) return "That code is wrong or has expired.";
  return "The code couldn't be checked. Try again.";
}

export function DeviceApprovalDialog() {
  const request = useDeviceApprovalStore((state) => state.request);
  const open = useDeviceApprovalStore((state) => state.open);
  return open ? <DeviceApproval key={request} request={request} /> : null;
}

function DeviceApproval({ request }: { request: number }) {
  const user = useUserStore((state) => state.me);
  const server = useServerChoice((state) =>
    state.choice?.mode === "server" ? state.choice.url : "",
  );
  const [owner] = useState(() => ({
    id: user?.id,
    server,
    generation: readAPISessionGeneration(),
  }));
  const linked = useDeviceApprovalStore((state) => state.code);
  const fromLink = useDeviceApprovalStore((state) => state.linked);
  const [typed, setTyped] = useState(linked);
  const [step, setStep] = useState<Step>(() =>
    isDeviceCode(linked) ? { kind: "lookup", code: linked } : { kind: "entry" },
  );
  const [error, setError] = useState("");
  const [approving, setApproving] = useState(false);
  const alive = useRef(false);
  const pending = useRef(false);
  const current = useCallback(() => {
    const state = useDeviceApprovalStore.getState();
    return (
      alive.current &&
      state.open &&
      state.request === request &&
      Boolean(owner.id && owner.server) &&
      owner.id === useUserStore.getState().me?.id &&
      owner.server === currentAPIBase() &&
      owner.generation === readAPISessionGeneration() &&
      !isAPISessionTransitioning() &&
      !isAPISignedOut()
    );
  }, [owner, request]);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  useEffect(() => {
    if (!current() && useDeviceApprovalStore.getState().request === request) closeDeviceApproval();
  }, [current, request, user?.id, server]);

  const lookupCode = step.kind === "lookup" ? step.code : "";
  useEffect(() => {
    if (!lookupCode || !current()) return;
    const controller = new AbortController();
    deviceSignInAPI
      .lookup(lookupCode, controller.signal)
      .then((device) => {
        if (controller.signal.aborted || !current()) return;
        const expires = Date.parse(device.expires_at);
        if (!Number.isFinite(expires) || expires <= Date.now()) {
          setError("That code is wrong or has expired.");
          setStep({ kind: "entry" });
          return;
        }
        setStep({ kind: "confirm", code: lookupCode, device });
      })
      .catch(async (cause: unknown) => {
        // A code from a link never confirms a device: the person must have read it there.
        const typedHere = !fromLink || lookupCode !== linked;
        const confirmation =
          typedHere && unknownCode(cause)
            ? await deviceToConfirm().catch(() => undefined)
            : undefined;
        if (controller.signal.aborted || !current()) return;
        if (confirmation) {
          setStep({ kind: "trust", code: lookupCode, confirmation });
          return;
        }
        setError(lookupFailure(cause));
        setStep({ kind: "entry" });
      });
    return () => controller.abort();
  }, [current, fromLink, linked, lookupCode]);

  const expires = step.kind === "confirm" ? Date.parse(step.device.expires_at) : undefined;
  useEffect(() => {
    if (expires === undefined || approving) return;
    const timeout = window.setTimeout(
      () => {
        if (!current()) return;
        setError("That code expired. Request a new code on the other device.");
        setStep({ kind: "entry" });
        setTyped("");
      },
      Math.max(0, expires - Date.now()),
    );
    return () => window.clearTimeout(timeout);
  }, [current, expires, approving]);

  const cancel = () => {
    if (pending.current) return;
    if (step.kind === "confirm" && current() && Date.parse(step.device.expires_at) > Date.now())
      void deviceSignInAPI.refuse(step.code).catch(() => undefined);
    if (useDeviceApprovalStore.getState().request === request) closeDeviceApproval();
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!isDeviceCode(typed) || !current() || step.kind !== "entry") return;
    setError("");
    setStep({ kind: "lookup", code: typed });
  };

  const approve = async () => {
    if (step.kind !== "confirm" || pending.current) return;
    if (!current() || Date.parse(step.device.expires_at) <= Date.now()) {
      if (useDeviceApprovalStore.getState().request === request) closeDeviceApproval();
      return;
    }
    pending.current = true;
    setApproving(true);
    try {
      await deviceSignInAPI.approve(step.code);
      if (!current()) return;
      closeDeviceApproval();
      notify({ message: `${step.device.name || "The device"} is signed in` });
    } catch {
      if (current())
        notify({ message: "The device couldn't be signed in. Try again.", tone: "error" });
    } finally {
      pending.current = false;
      if (current()) setApproving(false);
    }
  };

  if (step.kind === "trust")
    return (
      <DeviceConfirmationDialog
        confirmation={step.confirmation}
        accountId={owner.id ?? ""}
        typedCode={step.code}
        onClose={cancel}
        onResolved={() => undefined}
      />
    );

  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : cancel())}>
      <DialogContent
        size="sm"
        hideClose
        {...(step.kind === "confirm" ? {} : { "aria-describedby": undefined })}
      >
        {step.kind === "confirm" ? (
          <>
            <DialogHeader>
              <DialogTitle>Sign in this device?</DialogTitle>
              <DialogDescription>
                Approve only a sign-in you started. Check the account, server and code against the
                other device.
              </DialogDescription>
            </DialogHeader>
            <DialogBody>
              <PropertyList
                layout="grouped"
                label="Device"
                items={[
                  { label: "Device", value: step.device.name || "Unnamed device" },
                  { label: "Account", value: user?.email || user?.username || "Misty" },
                  { label: "Server", value: serverHost(server) },
                  { label: "Code", value: step.code },
                  {
                    label: "Expires",
                    value: new Date(step.device.expires_at).toLocaleTimeString(),
                  },
                ]}
              />
            </DialogBody>
            <DialogFooter>
              <Button variant="quiet" size="lg" disabled={approving} onClick={cancel}>
                Cancel
              </Button>
              <Button
                variant="primary"
                size="lg"
                disabled={approving}
                onClick={() => void approve()}
              >
                Approve
              </Button>
            </DialogFooter>
          </>
        ) : (
          <form className="grid gap-4" onSubmit={submit}>
            <DialogHeader>
              <DialogTitle>Sign in a device</DialogTitle>
            </DialogHeader>
            <DialogBody>
              {step.kind === "lookup" ? (
                <PaneLoading inline label="Finding the device" />
              ) : (
                <Field label="Code" error={error}>
                  <Input
                    autoFocus
                    autoComplete="off"
                    autoCapitalize="characters"
                    spellCheck={false}
                    placeholder={deviceCodePlaceholder}
                    maxLength={deviceCodePlaceholder.length}
                    value={typed}
                    onChange={(event) => {
                      setTyped(formatDeviceCode(event.target.value));
                      setError("");
                    }}
                  />
                </Field>
              )}
            </DialogBody>
            <DialogFooter>
              <Button type="button" variant="quiet" size="lg" onClick={cancel}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="primary"
                size="lg"
                disabled={step.kind === "lookup" || !isDeviceCode(typed)}
              >
                Continue
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
