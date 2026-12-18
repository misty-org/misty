import { useCallback, useEffect, useRef, useState } from "react";
import { Badge, Button, Input, Text, notify } from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  DEFAULT_OAUTH_REDIRECT_URI,
  OAUTH_BROKER_ENV_PREFIXES,
  OAUTH_BROKER_PROVIDER_LABELS,
  OAUTH_CALLBACK_EVENT,
  disconnectOAuthProvider,
  exchangeOAuthBrokerCode,
  generatePkcePair,
  getOAuthProviderStatus,
  listOAuthBrokerProviders,
  parseOAuthCallbackUrl,
  startOAuthBrokerFlow,
  type OAuthBrokerProvider,
  type OAuthBrokerProviderId,
  type OAuthCallbackEventDetail,
  type OAuthKeyringStatus,
} from "./oauth_broker_client";

interface PendingAuth {
  state: string;
  verifier?: string;
  callbackUrl: string;
}

export function OAuthBrokerConnect({
  provider,
  label,
  scope,
  compact = false,
  deferLoad = false,
  onConnected,
  onDisconnected,
}: {
  provider: OAuthBrokerProviderId;
  label?: string;
  scope?: string;
  compact?: boolean;
  deferLoad?: boolean;
  onConnected?(): void;
  onDisconnected?(): void;
}) {
  const displayName = label ?? OAUTH_BROKER_PROVIDER_LABELS[provider];
  const envPrefix = OAUTH_BROKER_ENV_PREFIXES[provider];
  const desktop = hasTauriInternals();

  const [loaded, setLoaded] = useState(!deferLoad);
  const [brokerInfo, setBrokerInfo] = useState<OAuthBrokerProvider | null>(null);
  const [keyringStatus, setKeyringStatus] = useState<OAuthKeyringStatus | null>(null);
  const [pending, setPending] = useState<PendingAuth | null>(null);
  const [callbackInput, setCallbackInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const completingRef = useRef(false);

  const refresh = useCallback(async () => {
    const controller = new AbortController();
    const [providers, status] = await Promise.all([
      listOAuthBrokerProviders(controller.signal).catch(() => []),
      desktop ? getOAuthProviderStatus(provider).catch(() => null) : Promise.resolve(null),
    ]);
    setBrokerInfo(providers.find((item) => item.id === provider) ?? null);
    setKeyringStatus(status);
    setLoaded(true);
  }, [desktop, provider]);

  useEffect(() => {
    if (deferLoad) return;
    void refresh();
  }, [deferLoad, refresh]);

  const handleStart = async () => {
    if (busy) return;
    setError("");
    setBusy(true);
    try {
      const pkce = brokerInfo?.supportsPkce !== false ? await generatePkcePair() : undefined;
      const started = await startOAuthBrokerFlow(provider, {
        redirectUri: DEFAULT_OAUTH_REDIRECT_URI,
        codeChallenge: pkce?.challenge,
        scope,
      });
      setPending({
        state: started.state,
        verifier: pkce?.verifier,
        callbackUrl: started.callback_url,
      });
      await openExternalLink(started.authorize_url);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not start ${displayName} OAuth.`);
    } finally {
      setBusy(false);
    }
  };

  const completeWithUrl = useCallback(
    async (rawUrl: string) => {
      if (!pending || !rawUrl.trim() || completingRef.current) return;
      completingRef.current = true;
      setError("");
      setBusy(true);
      try {
        const { code } = parseOAuthCallbackUrl(rawUrl, pending.state);
        const result = await exchangeOAuthBrokerCode(provider, {
          code,
          redirectUri: pending.callbackUrl,
          codeVerifier: pending.verifier,
        });
        setKeyringStatus(result.status);
        setPending(null);
        setCallbackInput("");
        notify({ message: `Connected ${displayName} via OAuth.` });
        onConnected?.();
      } catch (cause) {
        setError(
          cause instanceof Error ? cause.message : `Could not complete ${displayName} OAuth.`,
        );
      } finally {
        completingRef.current = false;
        setBusy(false);
      }
    },
    [displayName, onConnected, pending, provider],
  );

  useEffect(() => {
    if (!pending) return;
    const onCallback = (event: Event) => {
      const detail = (event as CustomEvent<OAuthCallbackEventDetail>).detail;
      if (!detail || detail.state !== pending.state) return;
      if (detail.error) {
        setError(detail.error);
        setPending(null);
        return;
      }
      if (detail.url) {
        setCallbackInput(detail.url);
        void completeWithUrl(detail.url);
      }
    };
    window.addEventListener(OAUTH_CALLBACK_EVENT, onCallback);
    return () => window.removeEventListener(OAUTH_CALLBACK_EVENT, onCallback);
  }, [completeWithUrl, pending]);

  const handleComplete = async () => {
    if (busy) return;
    await completeWithUrl(callbackInput);
  };

  const handleDisconnect = async () => {
    if (busy) return;
    setError("");
    setBusy(true);
    try {
      await disconnectOAuthProvider(provider);
      setKeyringStatus({
        provider,
        connected: false,
        mode: "none",
        protection: "os-keyring",
      });
      notify({ message: `Disconnected ${displayName}.` });
      onDisconnected?.();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not disconnect ${displayName}.`);
    } finally {
      setBusy(false);
    }
  };

  const connected = Boolean(keyringStatus?.connected);
  const configured = Boolean(brokerInfo?.configured);

  if (!loaded) {
    return (
      <div className="flex items-center justify-between gap-2 border-b border-edge px-3 py-2">
        <Text size="meta" tone="muted">
          Sign in with {displayName} OAuth or enter an API key below.
        </Text>
        <Button size="sm" variant="quiet" disabled={busy} onClick={() => void refresh()}>
          Use OAuth
        </Button>
      </div>
    );
  }

  return (
    <div
      className={
        compact
          ? "flex flex-col gap-2 border-b border-edge px-3 py-2"
          : "flex flex-col gap-2 rounded-lg border border-edge px-3 py-2.5"
      }
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Text size="meta" weight="medium">
            {displayName}
          </Text>
          {connected ? (
            <Badge tone="green">Connected</Badge>
          ) : configured ? (
            <Badge tone="blue">OAuth ready</Badge>
          ) : (
            <Badge>CLI / PAT fallback</Badge>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          {connected ? (
            <Button
              size="sm"
              variant="secondary"
              disabled={busy || !desktop}
              onClick={() => void handleDisconnect()}
            >
              Disconnect
            </Button>
          ) : configured ? (
            <Button
              size="sm"
              variant="primary"
              disabled={busy || !desktop}
              onClick={() => void handleStart()}
            >
              Connect with {displayName}
            </Button>
          ) : null}
        </div>
      </div>

      {connected ? (
        <Text size="meta" tone="muted">
          Stored in OS keyring. Tokens are never saved on the Misty server.
        </Text>
      ) : !configured ? (
        <Text size="meta" tone="muted">
          OAuth not configured on this server (set {envPrefix}_* or use a personal access token /
          local CLI).
        </Text>
      ) : null}

      {pending && (
        <div className="flex flex-col gap-1.5 pt-1">
          <Text size="meta" tone="muted">
            Approve in your browser to finish automatically, or paste the callback URL below.
          </Text>
          <div className="flex items-center gap-1.5">
            <Input
              aria-label={`${displayName} callback URL`}
              value={callbackInput}
              onChange={(e) => setCallbackInput(e.target.value)}
              placeholder="misty://oauth/callback?code=...&state=..."
              className="flex-1"
            />
            <Button
              size="sm"
              variant="primary"
              disabled={busy || !callbackInput.trim()}
              onClick={() => void handleComplete()}
            >
              Complete
            </Button>
            <Button
              size="sm"
              variant="quiet"
              disabled={busy}
              onClick={() => {
                setPending(null);
                setCallbackInput("");
              }}
            >
              Cancel
            </Button>
          </div>
        </div>
      )}

      {error && (
        <Text role="alert" size="meta" tone="danger">
          {error}
        </Text>
      )}
    </div>
  );
}
