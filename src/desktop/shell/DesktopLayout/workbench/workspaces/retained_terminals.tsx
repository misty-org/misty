import { useCallback, useLayoutEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { TerminalView } from "@/features/agents";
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

export function useProjectionPublisher(id: string, node: ReactNode | undefined) {
  useLayoutEffect(() => {
    useProjections.getState().set(id, node);
  }, [id, node]);
  useLayoutEffect(() => () => useProjections.getState().set(id, undefined), [id]);
}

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

export function isScopedTerminalId(id: string): boolean {
  return id.startsWith("mode-terminal-") || id.startsWith("tui-");
}

function RetainedTerminal({
  id,
  scope,
  folder,
  active,
  live,
}: {
  id: string;
  scope: string;
  folder: string;
  active: boolean;
  live: { workspaceId: string };
}) {
  const projection = useProjections((state) => (active ? state.byId[id] : undefined));
  // Only scoped PTY IDs (mode-terminal-* / tui-*) can attach via project_terminal_open.
  // Structured sessions (sess_*) have no retained PTY; agent terminals also need a resolved folder.
  if (!isScopedTerminalId(id)) return null;
  if (!folder && id.startsWith("mode-terminal-agent-")) return null;
  return (
    <div
      hidden={!active}
      className={active ? "flex min-h-0 min-w-0 flex-1 flex-col" : "hidden"}
    >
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

/** Every agent session's terminal stays mounted in one detached dock, as Orca keeps its panes. */
export function RetainedTerminals({
  dock,
  scope,
  workspaceId,
  folder,
  ids,
  active,
}: {
  dock: HTMLElement;
  scope: string;
  workspaceId: string;
  folder: string;
  ids: readonly string[];
  active: string | undefined;
}) {
  const live = { workspaceId };
  return createPortal(
    ids
      .filter((id) => !parsePairedTarget(id) && isScopedTerminalId(id))
      .map((id) => (
        <RetainedTerminal
          key={id}
          id={id}
          scope={scope}
          folder={folder}
          active={id === active}
          live={live}
        />
      )),
    dock,
  );
}
