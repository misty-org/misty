import { useLayoutEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  OnePasswordReference,
  OptionSelect,
  Text,
  isOnePasswordAccount,
  type OnePasswordCheck,
} from "@misty/ui";
import {
  setOnePasswordAccount,
  useOnePasswordAccount,
} from "@/features/engine-config/onepassword_account";
import {
  apiSessionInvalidEvent,
  isAPISessionTransitioning,
  readAPISessionGeneration,
} from "@/api/client/session";
import { mcpAPI } from "./api";
import {
  checkReference,
  destinations,
  engineLabel,
  planSecretServer,
  type SecretServer,
  type Destination,
} from "./secret_reference";
import type { McpInventory } from "./types";

export function McpSecretDialog({
  inventory,
  scope = "default",
  onClose,
  onAdded,
}: {
  inventory: McpInventory | null;
  scope?: string;
  onClose: () => void;
  onAdded: () => void;
}) {
  const savedAccount = useOnePasswordAccount(scope);
  const [session] = useState(readAPISessionGeneration);
  const mounted = useRef(false);
  const [fields, setFields] = useState<SecretServer>(() => ({
    destination: "env",
    engine: "",
    name: "",
    target: "",
    key: "",
    reference: "",
  }));
  const [account, setAccount] = useState("");
  const [status, setStatus] = useState<OnePasswordCheck>();
  const [phase, setPhase] = useState<"edit" | "checking" | "review" | "saving">("edit");
  const [error, setError] = useState("");
  const busy = phase === "checking" || phase === "saving";
  const review = phase === "review" || phase === "saving";
  const engines = destinations(inventory, fields.destination);
  const plan = planSecretServer(fields, inventory);
  const header = fields.destination !== "env";
  const validSession = () =>
    mounted.current && !isAPISessionTransitioning() && session === readAPISessionGeneration();
  useLayoutEffect(() => {
    mounted.current = true;
    window.addEventListener(apiSessionInvalidEvent, onClose);
    return () => {
      mounted.current = false;
      window.removeEventListener(apiSessionInvalidEvent, onClose);
    };
  }, [onClose]);
  function change(update: Partial<SecretServer>) {
    if (busy || review) return;
    setError("");
    if (update.reference !== undefined || update.destination !== undefined) setStatus(undefined);
    setFields({ ...fields, ...update });
  }
  const check = async () => {
    if (!validSession()) {
      onClose();
      return;
    }
    setPhase("checking");
    setError("");
    const result = await checkReference(fields.reference, fields.destination, account);
    if (!validSession()) return;
    setStatus(result);
    setPhase("edit");
  };
  const add = async () => {
    if (account || phase !== "review" || status !== "ready" || !("request" in plan)) return;
    if (!validSession()) {
      onClose();
      return;
    }
    setPhase("saving");
    try {
      await mcpAPI.add(plan.request);
    } catch {
      if (validSession()) {
        setError(
          "Couldn’t confirm the server was added. Check the CLI’s MCP settings before retrying.",
        );
        setPhase("edit");
      }
      return;
    }
    if (validSession()) onAdded();
  };
  const inputProps = {
    autoComplete: "off",
    autoCapitalize: "none",
    spellCheck: false,
    "data-1p-ignore": true,
    disabled: busy,
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && phase !== "saving") onClose();
      }}
    >
      <DialogContent layout="scroll" size="md">
        <DialogHeader>
          <DialogTitle>{review ? "Review MCP server" : "1Password for MCP"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          {review ? (
            <>
              <Text weight="semibold" wrap>
                {fields.name.trim()}
              </Text>
              {"request" in plan ? (
                <>
                  <Text wrap>{plan.detail}</Text>
                  <Text size="control" wrap>
                    {fields.destination === "bearer" ? "Bearer " : ""}
                    {fields.reference}
                  </Text>
                </>
              ) : (
                <FieldError message={plan.error} />
              )}
              <Text size="control" wrap tone="muted">
                Only the reference is saved to the CLI’s user configuration on this computer. The
                selected CLI can use this server outside Misty. The configuration applies across
                Spaces and accounts on this device.
              </Text>
              <Text size="control" wrap>
                Only add a server you trust with this value. The CLI may start it in future
                sessions. Misty won’t start it here or add it to an agent’s tools.
              </Text>
            </>
          ) : (
            <>
              <Field label="Use reference as">
                <OptionSelect
                  value={fields.destination}
                  disabled={busy}
                  options={[
                    { label: "Environment variable", value: "env" },
                    { label: "HTTP header", value: "header" },
                    { label: "Authorization bearer token", value: "bearer" },
                  ]}
                  onValueChange={(value) => {
                    const destination = value as Destination;
                    change({ destination, key: "", engine: "", target: "" });
                  }}
                />
              </Field>
              <OnePasswordReference
                reference={fields.reference}
                account={account}
                onAccountChange={(value) => {
                  setAccount(value);
                  setStatus(undefined);
                  setError("");
                }}
                status={status}
                disabled={busy}
                checking={phase === "checking"}
                onChange={(reference) => change({ reference })}
                onCheck={() => void check()}
              />
              {savedAccount && !account.trim() && (
                <div className="flex items-center justify-between gap-2">
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    onClick={() => {
                      setAccount(savedAccount);
                      setStatus(undefined);
                      setError("");
                    }}
                  >
                    {`Use saved account (${savedAccount})`}
                  </Button>
                </div>
              )}
              {account.trim() &&
                isOnePasswordAccount(account.trim()) &&
                account.trim() !== savedAccount && (
                  <div className="flex items-center justify-end gap-2">
                    <Button
                      type="button"
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() => setOnePasswordAccount(scope, account.trim())}
                    >
                      Remember account
                    </Button>
                  </div>
                )}
              {account ? (
                <Text tone="muted" wrap size="meta">
                  This check uses the named account once. Saved MCP references use the active CLI
                  account. Clear the account field and check again to add a server.
                </Text>
              ) : engines.length ? (
                <>
                  <Field label="Save in">
                    <OptionSelect
                      value={fields.engine}
                      disabled={busy}
                      options={[
                        { label: "Choose a CLI", value: "" },
                        ...engines.map((item) => ({ label: engineLabel[item.id], value: item.id })),
                      ]}
                      onValueChange={(engine) => change({ engine })}
                    />
                  </Field>
                  <Field label="New server name">
                    <Input
                      {...inputProps}
                      value={fields.name}
                      placeholder="my-service"
                      onChange={(event) => change({ name: event.target.value })}
                    />
                  </Field>
                  <Field
                    label={
                      header
                        ? "HTTPS endpoint without credentials"
                        : "Local executable name without arguments"
                    }
                  >
                    <Input
                      {...inputProps}
                      value={fields.target}
                      placeholder={header ? "https://example.com/mcp" : "service-mcp"}
                      onChange={(event) => change({ target: event.target.value })}
                    />
                  </Field>
                  {fields.destination !== "bearer" && (
                    <Field label={header ? "Header name" : "Variable name"}>
                      <Input
                        {...inputProps}
                        value={fields.key}
                        placeholder={header ? "X-API-Key" : "API_KEY"}
                        onChange={(event) => change({ key: event.target.value })}
                      />
                    </Field>
                  )}
                  {status === "ready" && "error" in plan && <FieldError message={plan.error} />}
                </>
              ) : (
                <Text tone="muted" wrap size="meta">
                  No compatible CLI is available for this type. You can still check a reference.
                </Text>
              )}
              <FieldError message={error} />
            </>
          )}
          <Text size="meta" wrap tone="muted">
            Misty reads the value from 1Password when it shares this server with a different local
            CLI at launch. The CLI that owns the server handles its own configuration and may treat
            the reference as plain text.
          </Text>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={phase === "saving"} onClick={onClose}>
            Cancel
          </Button>
          {review ? (
            <>
              <Button disabled={busy} onClick={() => setPhase("edit")}>
                Back
              </Button>
              <Button
                disabled={busy || !("request" in plan)}
                variant="primary"
                onClick={() => void add()}
              >
                Add server
              </Button>
            </>
          ) : (
            <Button
              disabled={!!account || busy || status !== "ready" || !("request" in plan)}
              variant="primary"
              onClick={() => setPhase("review")}
            >
              Review server
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
