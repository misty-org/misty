import { useCachedResource } from "@/api/cache/cached_resource";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { Button, ErrorState, Input, LogoTile, PaneLoading, useNotice } from "@misty/ui";
import { useEffect, useState, type FormEvent } from "react";
import { DirectAppLogo } from "./DirectAppLogo";
import { directAppsAPI, listenDirectApps, type DirectConnection } from "./direct_api";

const message = (reason: unknown, fallback: string) =>
  reason instanceof Error ? reason.message : fallback;

function addressOf(text: string): { url: string; name: string } | null {
  const typed = text.trim();
  if (!typed) return null;
  try {
    const url = new URL(/^[a-z]+:\/\//i.test(typed) ? typed : `https://${typed}`);
    const name = url.hostname.replace(/^(www|mcp|api)\./, "");
    return { url: url.toString(), name };
  } catch {
    return null;
  }
}

export function ConnectedAppsSection() {
  const connectionsList = useCachedResource("direct-apps/connections", () => directAppsAPI.list(), {
    persist: "device",
  });
  const connections = connectionsList.data ?? null;
  const loadConnections = connectionsList.reload;
  const [address, setAddress] = useState("");
  const [pending, setPending] = useState<string | null>(null);
  const [disconnecting, setDisconnecting] = useState("");
  const [error, setError] = useState("");
  const loadError =
    !connectionsList.data && !connectionsList.loading && connectionsList.error
      ? message(connectionsList.error, "Connected apps could not be loaded.")
      : "";

  useEffect(() => {
    const stop = listenDirectApps((outcome) => {
      setPending(null);
      if (!outcome.ok) setError(outcome.message ?? "The sign-in didn’t finish.");
      void loadConnections();
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [loadConnections]);

  const target = addressOf(address);
  const connect = async (event: FormEvent) => {
    event.preventDefault();
    if (!target || pending !== null) return;
    setError("");
    try {
      const { url } = await directAppsAPI.connect(target.url, target.name);
      setPending(target.name);
      setAddress("");
      await openExternalLink(url);
    } catch (reason) {
      setPending(null);
      setError(message(reason, `${target.name} couldn’t be connected.`));
    }
  };

  const disconnect = async (connection: DirectConnection) => {
    if (disconnecting) return;
    setDisconnecting(connection.id);
    setError("");
    try {
      await directAppsAPI.disconnect(connection.id);
      await loadConnections();
    } catch (reason) {
      setError(message(reason, `${connection.name} couldn’t be disconnected.`));
    } finally {
      setDisconnecting("");
    }
  };

  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });

  if (loadError) {
    return (
      <ErrorState
        inline
        title="Apps couldn't load"
        line={loadError}
        action={{
          label: "Try again",
          variant: "secondary",
          onClick: () => void connectionsList.reload(),
        }}
      />
    );
  }
  if (!connections) return <PaneLoading label="Connected apps" inline />;

  return (
    <>
      {connections.map((connection) => (
        <Row
          key={connection.id}
          label={connection.name}
          leading={
            <LogoTile size="sm">
              <DirectAppLogo app={connection.app} name={connection.name} size={20} />
            </LogoTile>
          }
        >
          <Button
            variant="quiet"
            size="sm"
            disabled={disconnecting === connection.id}
            onClick={() => void disconnect(connection)}
          >
            Disconnect
          </Button>
        </Row>
      ))}
      {pending ? (
        <Row
          label={`Waiting for ${pending}`}
          description="Finish signing in to the app in your browser, then come back here."
        >
          {null}
        </Row>
      ) : null}
      <Row label="Connect an app" description="Sign in to an external MCP app by its address.">
        <form className="flex min-w-0 items-center gap-2" onSubmit={(event) => void connect(event)}>
          <Input
            aria-label="App address"
            className="w-60 min-w-0"
            value={address}
            placeholder="https://mcp.example.com/mcp"
            disabled={pending !== null}
            onChange={(event) => setAddress(event.target.value)}
          />
          <Button type="submit" variant="secondary" disabled={!target || pending !== null}>
            Connect
          </Button>
        </form>
      </Row>
    </>
  );
}
