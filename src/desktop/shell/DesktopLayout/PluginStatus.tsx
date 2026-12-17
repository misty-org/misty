import { useLayoutEffect, useState } from "react";
import { create } from "zustand";
import { PluginStatusBarItems, type PluginStatusContribution } from "@misty/ui";
import { useSpaceWindowStore } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
import { InstalledPluginStatus, pluginScope } from "@/features/plugins";
import { useWindowSpace } from "@/features/spaces";
import { navigationKey, useNavigationOwner } from "./shell_modes";

type Entry = { scope: string; contribution: PluginStatusContribution };
const useEntries = create<{ items: ReadonlyMap<symbol, Entry> }>(() => ({ items: new Map() }));

// Only these trusted Misty actions can be named. Declarations never supply callbacks.
const commands = new Map<string, () => void>([
  ["misty.settings", () => openSettings("general")],
  ["misty.shortcuts", () => openSettings("shortcuts")],
]);

function useScope() {
  const { account, profile, windowId } = useNavigationOwner();
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  return navigationKey(account, profile, windowId, space);
}

/**
 * Publish immutable status data for the lifetime of a mounted Misty feature.
 * Pin it to the original scope so retaining a pane cannot promote its data into
 * another account, profile, window or Space. Mount a new owner for a new scope.
 */
export function usePluginStatusContribution(contribution: PluginStatusContribution) {
  const current = useScope();
  const [scope] = useState(current);
  const [token] = useState(() => Symbol());
  useLayoutEffect(() => {
    if (current !== scope) return;
    useEntries.setState(({ items }) => ({
      items: new Map(items).set(token, { scope, contribution }),
    }));
  }, [token, current, scope, contribution]);
  useLayoutEffect(
    () => () => {
      useEntries.setState(({ items }) => {
        const next = new Map(items);
        next.delete(token);
        return { items: next };
      });
    },
    [token],
  );
}

function PluginStatus({ alignment }: { alignment: "left" | "right" }) {
  const scope = useScope();
  const { account, profile } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const items = useEntries((state) => state.items);
  const contributions = Array.from(items.values())
    .filter((entry) => entry.scope === scope)
    .map((entry) => entry.contribution);
  return (
    <>
      <PluginStatusBarItems
        alignment={alignment}
        contributions={contributions}
        commands={commands}
      />
      {account && (!id || space?.id === id) && (
        <InstalledPluginStatus
          scope={pluginScope(account, profile, id)}
          workspace={!!id}
          alignment={alignment}
        />
      )}
    </>
  );
}

export function PluginStatusStart() {
  return <PluginStatus alignment="left" />;
}

export function PluginStatusEnd() {
  return <PluginStatus alignment="right" />;
}
