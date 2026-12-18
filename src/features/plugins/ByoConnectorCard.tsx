import { useEffect, useState } from "react";
import { Badge, Button, Input, Surface, Text, notify } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  disconnectByoProvider,
  getByoProviderStatus,
  setByoProviderToken,
  type ByoConnectorProviderId,
} from "./oauth_broker_client";

export interface ByoConnectorCardProps {
  provider: ByoConnectorProviderId;
  name: string;
  description: string;
  placeholder: string;
}

export function ByoConnectorCard({
  provider,
  name,
  description,
  placeholder,
}: ByoConnectorCardProps) {
  const desktop = hasTauriInternals();
  const [token, setToken] = useState("");
  const [stored, setStored] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void getByoProviderStatus(provider)
      .then((status) => {
        if (active) setStored(Boolean(status?.connected));
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [desktop, provider]);

  const handleSave = async () => {
    const trimmed = token.trim();
    if (!trimmed) return;
    setBusy(true);
    setError("");
    try {
      const status = await setByoProviderToken(provider, trimmed);
      setStored(Boolean(status?.connected));
      setToken("");
      notify({ message: `Saved ${name} bot token in your OS keyring.` });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not save ${name} token.`);
    } finally {
      setBusy(false);
    }
  };

  const handleDisconnect = async () => {
    setBusy(true);
    setError("");
    try {
      await disconnectByoProvider(provider);
      setStored(false);
      notify({ message: `Removed ${name} bot token from your OS keyring.` });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not remove ${name} token.`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-2.5 p-4">
      <div className="flex items-center justify-between gap-2">
        <Text size="body" weight="semibold" tone="bright">
          {name}
        </Text>
        <Badge tone={stored ? "green" : undefined}>{stored ? "Keyring" : "BYO token"}</Badge>
      </div>
      <Text size="meta" tone="muted" wrap>
        {description}
      </Text>
      <Input
        type="password"
        aria-label={`${name} bot token`}
        placeholder={placeholder}
        value={token}
        onChange={(event) => setToken(event.target.value)}
        disabled={busy}
      />
      {error ? (
        <Text size="meta" tone="danger" role="alert">
          {error}
        </Text>
      ) : null}
      <div className="mt-auto flex items-center gap-2 pt-1">
        <Button
          size="sm"
          variant="secondary"
          disabled={busy || !token.trim()}
          onClick={() => void handleSave()}
        >
          Save token
        </Button>
        {stored ? (
          <Button
            size="sm"
            variant="quiet"
            disabled={busy}
            onClick={() => void handleDisconnect()}
          >
            Disconnect
          </Button>
        ) : null}
      </div>
    </Surface>
  );
}
