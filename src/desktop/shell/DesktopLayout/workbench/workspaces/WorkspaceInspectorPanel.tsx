import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  WorkspaceInspector,
  Text,
  notify,
  type InspectorTab,
  type WorkspaceEntry,
} from "@misty/ui";
import { usePreviewTarget } from "./preview_target";
import { InspectorComputers } from "@/desktop/shell/DesktopLayout/ConnectionStatus";
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
import { controlResourceSession } from "@/features/agents";
import { useWindowSpace } from "@/features/spaces";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  readInspectorInventory,
  type InspectorInventory,
  validTerminalOrigin,
} from "./inspector_ports";

type PanelProps = {
  scope: string;
  entries: readonly WorkspaceEntry[];
  active?: string;
  initialTab?: InspectorTab;
  spaceId: string | null;
  inline?: boolean;
  onClose(): void;
};

export function WorkspaceInspectorPanel({
  scope,
  entries,
  active,
  spaceId,
  inline,
  onClose,
  initialTab,
}: PanelProps) {
  const [tab, setTab] = useState<InspectorTab>(initialTab ?? "ports");
  const [inventory, setInventory] = useState<InspectorInventory>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(true);
  const [revision, setRevision] = useState(0);
  const space = useWindowSpace();
  const target = usePreviewTarget((s) => s.target);
  const mounted = useRef(false);
  const generation = useRef(0);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  useEffect(() => {
    const id = ++generation.current;
    if (tab === "connections") return;
    let active = true;
    const current = () => active && mounted.current && generation.current === id;
    setBusy(true);
    setError(undefined);
    void readInspectorInventory(scope, entries, tab === "ports", current)
      .then(
        (result) => {
          if (current()) setInventory(result);
        },
        () => {
          if (current()) {
            setInventory(undefined);
            setError("Couldn’t read the local terminal inventory. Refresh to try again.");
          }
        },
      )
      .finally(() => {
        if (current()) setBusy(false);
      });
    return () => {
      active = false;
    };
  }, [tab, revision, scope, entries]);
  const refresh = () => setRevision((n) => n + 1);
  function eligible(source: InspectorInventory | undefined, id: string, origin: string) {
    return Boolean(
      target &&
      target === usePreviewTarget.getState().target &&
      target.scope === scope &&
      target.workspace === active &&
      target.root &&
      source?.previews.get(id)?.has(origin) &&
      source.sessions.some((item) => item.id === id && item.folder === target.root) &&
      source.terminals.some((item) => item.id === id && item.workspace?.id === active),
    );
  }
  async function act(id: string, action: "open" | "copy" | "reveal" | "preview", origin?: string) {
    const ticket = generation.current;
    const current = () => mounted.current && generation.current === ticket;
    const session = inventory?.sessions.find((item) => item.id === id);
    if (!session) return;
    try {
      if (action === "reveal") {
        await controlResourceSession(scope, session, "reveal", current);
        if (!current()) return;
        showFloatingTerminal.run(scope);
        onClose();
        return;
      }
      if (!validTerminalOrigin(origin)) return;
      const fresh = await readInspectorInventory(scope, entries, true, current, id);
      if (!current()) return;
      if (
        !fresh.sessions.some((item) => item.id === session.id && item.folder === session.folder) ||
        !fresh.terminals.some((item) => item.id === session.id && item.origins.includes(origin))
      ) {
        notify({ message: "This terminal link is no longer available." });
        refresh();
        return;
      }
      if (action === "preview") {
        if (!target || !eligible(fresh, id, origin)) {
          notify({ message: "Choose a terminal in the current linked workspace." });
          refresh();
          return;
        }
        generation.current++;
        target.open(id, origin);
        onClose();
        return;
      }
      if (action === "open") await openExternalLink(origin);
      else {
        await navigator.clipboard.writeText(origin);
        if (current()) notify({ message: "Link copied." });
      }
    } catch {
      if (!current()) return;
      notify({ tone: "error", message: "This terminal or link is unavailable." });
      refresh();
    }
  }
  return (
    <WorkspaceInspector
      inline={inline}
      tab={tab}
      active={active}
      terminals={inventory?.terminals ?? []}
      busy={busy}
      onTabChange={(next) => {
        if (tab === next) return;
        generation.current++;
        setInventory(undefined);
        setError(undefined);
        setBusy(true);
        setTab(next);
      }}
      error={error}
      onClose={onClose}
      onRefresh={refresh}
      previewAction={(id, origin) =>
        eligible(inventory, id, origin) ? () => void act(id, "preview", origin) : undefined
      }
      onOpen={(id, origin) => void act(id, "open", origin)}
      onCopy={(id, origin) => void act(id, "copy", origin)}
      onReveal={(id) => void act(id, "reveal")}
      connections={
        !spaceId || space?.is_personal ? (
          <InspectorComputers onClose={onClose} />
        ) : (
          <Text tone="muted" wrap>
            Switch to Personal to inspect your paired computers.
          </Text>
        )
      }
    />
  );
}
