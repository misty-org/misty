import { useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@/shared/platform/native_invoke";
import { mcpAPI, type McpInventory } from "@/features/engine-config/mcp";
import { restore, type Installation } from "./library";
import type { Release } from "./manifest";
import { personalLibrary, serverChoices, serverRequest } from "./plugin_servers";

interface Target {
  release: Release;
  revision: number;
  current?: Installation;
}

export function usePluginServers(scope: string, review: Target | undefined, stale: boolean) {
  const [inventory, setInventory] = useState<McpInventory>();
  const [notice, setNotice] = useState<string>();
  const [pending, setPending] = useState(false);
  const generation = useRef<symbol | null>(null);
  const inFlight = useRef(false);
  useLayoutEffect(() => {
    generation.current = Symbol();
    setInventory(undefined);
    setNotice(undefined);
    setPending(false);
    inFlight.current = false;
    return () => {
      generation.current = null;
    };
  }, [scope, review, stale]);

  if (!review?.release.manifest.contributes.mcpServers.length) return { pending: false };
  const { release, current, revision } = review;
  const items = release.manifest.contributes.mcpServers;
  const hint = !personalLibrary(scope)
    ? "To configure a CLI for this computer, import the same plugin in Personal."
    : !current?.enabled || current.release.identity !== release.identity
      ? "Install and enable this release to review it for a local CLI."
      : undefined;

  async function configure(target?: { name: string; engine: string }) {
    if (inFlight.current || hint || stale) return;
    const id = generation.current;
    if (!id) return;
    inFlight.current = true;
    setPending(true);
    setNotice(undefined);
    let submitted = false;
    try {
      const latest = await mcpAPI.inventory(null);
      if (generation.current !== id) return;
      setInventory(latest);
      if (!target) return;

      const { name, engine } = target;
      const choice = serverChoices(latest, name).find((c) => c.id === engine);
      if (!choice || choice.reason) {
        setNotice("The CLI or server name is unavailable. Check your local configuration.");
        return;
      }
      // A removal, rollback or switch in another window invalidates this approval.
      const fresh = restore(
        await invoke<{ revision: number; state: unknown }>("settings_session_state", {
          scope: "plugins.v1:" + scope,
        }),
      );
      if (generation.current !== id) return;
      const pinned = fresh.installed.find((i) => i.release.key === release.key);
      const server = pinned?.release.manifest.contributes.mcpServers.find((s) => s.name === name);
      if (
        fresh.revision !== revision ||
        !pinned?.enabled ||
        pinned.release.identity !== release.identity ||
        !server
      ) {
        setInventory(undefined);
        setNotice("Plugins changed. Close this review and refresh the library.");
        return;
      }
      const request = serverRequest(server, engine);
      submitted = true;
      await mcpAPI.add(request);
      void import("@/features/agents")
        .then(({ computerKit }) => computerKit(true))
        .catch(() => {});
      void import("@/api/cache/cached_resource")
        .then(({ refreshWatchedCachedResources }) =>
          refreshWatchedCachedResources("engine-config/mcp:"),
        )
        .catch(() => {});
      const result = await mcpAPI.inventory(null);
      if (generation.current !== id) return;
      setInventory(result);
      const config = result.engines.find((item) => item.id === engine)?.config;
      const entry = config?.entries.find((item) => item.name === name && item.scope === "user");
      const verified =
        entry &&
        !config?.errors.length &&
        (server.command
          ? entry.command === server.command && entry.argsCount === (server.args?.length ?? 0)
          : entry.url === server.url);
      setNotice(
        verified
          ? name + " added to " + choice.label + (entry.enabled ? "." : " and currently disabled.")
          : "Check the CLI configuration. Misty couldn’t verify the change.",
      );
    } catch {
      if (generation.current !== id) return;
      setInventory(undefined);
      setNotice(
        submitted
          ? "Check the CLI configuration before trying again. Misty couldn’t verify the change."
          : "Couldn’t check the plugin and local CLI settings. Try again.",
      );
    } finally {
      if (generation.current === id) {
        inFlight.current = false;
        setPending(false);
      }
    }
  }
  const enabled = !hint && !stale;
  return {
    pending,
    servers: {
      items: items.map((server) => ({
        name: server.name,
        local: !!server.command,
        details: JSON.stringify(server, null, 2),
      })),
      hint,
      notice,
      choices: inventory && enabled ? (name: string) => serverChoices(inventory, name) : undefined,
      onCheck: enabled ? () => void configure() : undefined,
      onAdd:
        enabled && inventory
          ? (name: string, engine: string) => void configure({ name, engine })
          : undefined,
    },
  };
}
