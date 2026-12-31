import { useCallback, useEffect, useRef, useState } from "react";
import { Button, ButtonStack, Field, Input, PaneLoading } from "@misty-ui/desktop";
import { claimServer } from "@misty/work/account/serverInfo";
import { apiRequest } from "@/api/client/request";
import { chooseServer, currentAPIBase } from "@/api/deployment/serverChoice";
import { OwnerCodeForm, useAuth } from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { Problems } from "./Problems";
import { serverWizard } from "./serverWizard";

/** The one-time code from the server. Without SSH, the person runs a command there and types it. */
function useOwnerCode(address: string) {
  const [code, setCode] = useState("");
  const [minutes, setMinutes] = useState(0);
  const [busy, setBusy] = useState(Boolean(address));
  const [error, setError] = useState("");
  const read = useCallback(async () => {
    if (!address) return;
    setBusy(true);
    setError("");
    try {
      const made = await serverWizard.ownerCode(address);
      setCode(made.code);
      setMinutes(made.minutes);
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  }, [address]);
  // Each read makes a new code and ends the last one, so opening the page asks only once.
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    void read();
  }, [read]);
  const hint = address
    ? `Your server just made it. It works once${minutes ? `, for ${minutes} minutes` : ""}.`
    : "Run misty-server owner-code on the server to get one. It works once, for 30 minutes.";
  return { code, setCode, busy, error, read, hint };
}

/** Somebody already signed in to this server, before it had an owner. */
function ClaimServer({
  code,
  hint,
  onCodeChange,
  onOwned,
}: {
  code: string;
  hint: string;
  onCodeChange: (code: string) => void;
  onOwned: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const claim = async () => {
    setBusy(true);
    setError("");
    try {
      await claimServer(apiRequest, code.trim());
      onOwned();
    } catch (failure) {
      setError(errorText(failure));
      setBusy(false);
    }
  };
  return (
    <form
      noValidate
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void claim();
      }}
    >
      <Field label="Owner code" hint={hint}>
        <Input
          value={code}
          autoComplete="off"
          spellCheck={false}
          disabled={busy}
          onChange={(event) => onCodeChange(event.target.value)}
        />
      </Field>
      <Problems error={error} />
      <ButtonStack>
        <Button type="submit" variant="primary" size="lg" disabled={busy || !code.trim()}>
          Become the owner
        </Button>
      </ButtonStack>
    </form>
  );
}

/** Makes this person the owner of a server that has none, and signs this computer in to it. */
export function OwnerAccount({
  apiBase,
  address,
  onOwned,
}: {
  apiBase: string;
  /** Its SSH address, when this computer can ask the server for the code itself. */
  address: string;
  onOwned: () => void;
}) {
  const { user } = useAuth();
  const { code, setCode, busy, error, read, hint } = useOwnerCode(address);
  if (busy && !code) return <PaneLoading inline label="Getting the owner code" />;
  return (
    <div className="grid gap-4">
      {user ? (
        <ClaimServer code={code} hint={hint} onCodeChange={setCode} onOwned={onOwned} />
      ) : (
        <OwnerCodeForm
          code={code}
          onCodeChange={setCode}
          codeHint={hint}
          prepare={async () => {
            if (currentAPIBase() !== apiBase) await chooseServer(apiBase);
          }}
          onSuccess={onOwned}
        />
      )}
      <Problems error={error} />
      {address ? (
        <ButtonStack>
          <Button variant="quiet" size="lg" disabled={busy} onClick={() => void read()}>
            Get a new code
          </Button>
        </ButtonStack>
      ) : null}
    </div>
  );
}
