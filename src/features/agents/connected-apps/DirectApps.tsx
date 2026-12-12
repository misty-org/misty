import { Unplug } from "lucide-react";
import { useEffect, useState } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  Button,
  CatalogDone,
  ErrorState,
  Field,
  Input,
  LogoTile,
  MenuItem,
  PaneLoading,
  Shelf,
  ShelfItem,
  useNotice,
  Text,
} from "@misty/ui";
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

/** The apps this person has signed in to directly. Misty keeps no list of apps to offer. */
export function DirectApps() {
  const connectionsList = useCachedResource("direct-apps/connections", () => directAppsAPI.list(), {
    persist: "device",
  });
  const connections = connectionsList.data ?? null;
  const loadConnections = connectionsList.reload;
  const [address, setAddress] = useState("");
  const [pending, setPending] = useState<string | null>(null);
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
  const connect = async () => {
    if (!target) return;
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
    setError("");
    try {
      await directAppsAPI.disconnect(connection.id);
      await loadConnections();
    } catch (reason) {
      setError(message(reason, `${connection.name} couldn’t be disconnected.`));
    }
  };

  useNotice(Boolean(error), { message: error, tone: "error" });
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
    <div className="grid gap-2">
      <Shelf title="Connected apps">
        {pending ? (
          <li className="pt-2 lg:col-span-2">
            <Text as="p" size="meta" tone="muted" wrap className="m-0">
              Finish signing in to {pending} in your browser, then come back here.
            </Text>
          </li>
        ) : null}
        {connections.map((connection) => (
          <ShelfItem
            key={connection.id}
            logo={
              <LogoTile size="tile">
                <DirectAppLogo app={connection.app} name={connection.name} size={40} />
              </LogoTile>
            }
            title={connection.name}
            action={<CatalogDone label="Connected" />}
            menu={
              <MenuItem
                icon={Unplug}
                label="Disconnect"
                onSelect={() => void disconnect(connection)}
              />
            }
          />
        ))}
      </Shelf>
      <form
        className="grid gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void connect();
        }}
      >
        <Field label="Connect another app by its address">
          <Input
            value={address}
            placeholder="https://mcp.example.com/mcp"
            onChange={(event) => setAddress(event.target.value)}
          />
        </Field>
        <div>
          <Button type="submit" size="sm" disabled={!target || pending !== null}>
            Connect
          </Button>
        </div>
      </form>
    </div>
  );
}
