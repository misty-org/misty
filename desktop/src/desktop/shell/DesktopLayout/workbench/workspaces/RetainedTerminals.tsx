import { useCallback, useRef, type ReactNode } from "react";
import { create } from "zustand";
import { Portal } from "@misty/ui";
import { TerminalView } from "@/features/agents/work_screens";
import { parsePairedTarget } from "./execution_host_terminal";
import { leaveWorkspaceSession } from "./workspace_session_view";

interface Projections {
  byId: Record<string, ReactNode>;
  set(id: string, node: ReactNode | undefined): void;
}

const useProjections = create<Projections>((set) => ({
  byId: {},
  set: (id, node) =>
    set((state) => {
      if (node === undefined) {
        if (!(id in state.byId)) return state;
        const { [id]: _gone, ...rest } = state.byId;
        return { byId: rest };
      }
      return { byId: { ...state.byId, [id]: node } };
    }),
}));

export function createTerminalDock() {
  const dock = document.createElement("div");
  dock.dataset.slot = "retained-terminals";
  dock.className = "flex min-h-0 min-w-0 flex-1 flex-col";
  return dock;
}

/** Puts the persistent dock where the session's terminal belongs, and takes it back out on leaving. */
export function DockSlot({ dock }: { dock: HTMLElement }) {
  const place = useCallback(
    (slot: HTMLDivElement | null) => {
      if (slot) slot.appendChild(dock);
      else dock.remove();
    },
    [dock],
  );
  return <div className="flex min-h-0 min-w-0 flex-1 flex-col" ref={place} />;
}

// A dock that keeps each terminal apart gives every session an element of its own. It rests in
// the dock, out of sight, until a tab that is that session's terminal takes it.
const ownHosts = new WeakMap<HTMLElement, Map<string, HTMLElement>>();

function hostOf(dock: HTMLElement, id: string): HTMLElement {
  let hosts = ownHosts.get(dock);
  if (!hosts) ownHosts.set(dock, (hosts = new Map()));
  let host = hosts.get(id);
  if (!host) {
    host = document.createElement("div");
    host.dataset.agentTerminal = id;
    host.className = "flex min-h-0 min-w-0 flex-1 flex-col";
    hosts.set(id, host);
    dock.appendChild(host);
  }
  return host;
}

/**
 * Shows one session's own terminal here, from a dock that keeps its terminals apart
 * (`RetainedTerminals` with `apart`), and sends it back to rest in the dock on leaving. The
 * terminal itself stays mounted all along, so it comes back exactly as it was left.
 */
export function TerminalSlot({ dock, id }: { dock: HTMLElement; id: string }) {
  const own = useRef<HTMLDivElement | null>(null);
  const place = useCallback(
    (slot: HTMLDivElement | null) => {
      const host = hostOf(dock, id);
      if (slot) {
        own.current = slot;
        slot.appendChild(host);
        return;
      }
      // Another place may have taken the terminal already. Only what is still here goes back.
      if (own.current && host.parentElement === own.current) dock.appendChild(host);
      own.current = null;
    },
    [dock, id],
  );
  return <div className="flex min-h-0 min-w-0 flex-1 flex-col" ref={place} />;
}

export function isScopedTerminalId(id: string): boolean {
  return id.startsWith("mode-terminal-");
}

function RetainedTerminal({
  id,
  scope,
  folder,
  active,
  shown,
  live,
}: {
  id: string;
  scope: string;
  folder: string;
  /** Whether this is the session the workspace is on. Its ending leaves the session. */
  active: boolean;
  /** Whether it is drawn: the session the workspace is on, or any one in a dock that keeps them apart. */
  shown: boolean;
  live: { workspaceId: string };
}) {
  const projection = useProjections((state) => (active ? state.byId[id] : undefined));
  // Only scoped PTY IDs (mode-terminal-*) can attach via project_terminal_open.
  // Structured sessions (sess_*) have no retained PTY; agent terminals also need a resolved folder.
  if (!isScopedTerminalId(id)) return null;
  if (!folder && id.startsWith("mode-terminal-agent-")) return null;
  return (
    <div hidden={!shown} className={shown ? "flex min-h-0 min-w-0 flex-1 flex-col" : "hidden"}>
      <TerminalView
        id={id}
        cwd={folder}
        modeScope={scope}
        attachOnly
        projection={projection ?? null}
        onCloseTab={() => active && leaveWorkspaceSession(scope, live.workspaceId)}
        onGone={() => active && leaveWorkspaceSession(scope, live.workspaceId)}
      />
    </div>
  );
}

/**
 * Every agent session's terminal stays mounted in one detached dock. By default the dock shows
 * the terminal of the session the workspace is on, wherever a `DockSlot` puts the dock. `apart`
 * keeps each terminal in an element of its own instead, for a page where several sessions can be
 * on screen at once: each is shown where a `TerminalSlot` asks for it, and the dock itself only
 * holds the ones at rest, so the page keeps it hidden.
 */
export function RetainedTerminals({
  dock,
  scope,
  workspaceId,
  folder,
  ids,
  active,
  apart = false,
}: {
  dock: HTMLElement;
  scope: string;
  workspaceId: string;
  folder: string;
  ids: readonly string[];
  active: string | undefined;
  apart?: boolean;
}) {
  const live = { workspaceId };
  const kept = ids.filter((id) => !parsePairedTarget(id) && isScopedTerminalId(id));
  if (apart)
    return kept.map((id) => (
      <Portal key={id} container={hostOf(dock, id)}>
        <RetainedTerminal
          id={id}
          scope={scope}
          folder={folder}
          active={id === active}
          shown
          live={live}
        />
      </Portal>
    ));
  return (
    <Portal container={dock}>
      {kept.map((id) => (
        <RetainedTerminal
          key={id}
          id={id}
          scope={scope}
          folder={folder}
          active={id === active}
          shown={id === active}
          live={live}
        />
      ))}
    </Portal>
  );
}
