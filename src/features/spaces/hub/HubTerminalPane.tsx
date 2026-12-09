import { Terminal as TerminalIcon } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { PaneLoading, StateMark, Text } from "@misty/ui";
import {
  TerminalView,
  terminalAPI,
  useChatFolder,
  useTerminalLive,
  type KeptTerminal,
} from "@/features/agents";

function shortFolder(folder: string): string {
  return folder.split(/[\\/]/).filter(Boolean).pop() || folder || "Shell";
}

export function HubTerminalPane({
  paneKey,
  conversationId,
  initialTerminalId,
  initialFolder,
  terminals,
  onTerminalsChanged,
  onClosePane,
}: {
  paneKey: string;
  conversationId: string;
  initialTerminalId?: string;
  initialFolder?: string;
  terminals: KeptTerminal[];
  onTerminalsChanged: () => void;
  onClosePane?: () => void;
}) {
  const { folder: chatFolder, loaded } = useChatFolder(conversationId);
  const live = useTerminalLive((state) => state.byId);
  const [boundId, setBoundId] = useState<string>(initialTerminalId ?? "");
  const [boundFolder, setBoundFolder] = useState<string>(initialFolder ?? "");

  useEffect(() => {
    if (initialTerminalId) {
      setBoundId(initialTerminalId);
      if (initialFolder) setBoundFolder(initialFolder);
    }
  }, [initialTerminalId, initialFolder]);

  useEffect(() => {
    if (boundId && boundFolder) return;
    if (initialTerminalId) {
      const found = terminals.find((t) => t.id === initialTerminalId);
      if (found) {
        setBoundId(found.id);
        setBoundFolder(found.folder);
        return;
      }
    }
    if (!boundId && terminals.length > 0 && !initialTerminalId) {
      const first = terminals[0]!;
      setBoundId(first.id);
      setBoundFolder(first.folder);
      return;
    }
    if (!boundId && loaded && chatFolder) {
      setBoundId(`hub-${paneKey}-${crypto.randomUUID().slice(0, 8)}`);
      setBoundFolder(chatFolder);
    }
  }, [boundId, boundFolder, initialTerminalId, terminals, loaded, chatFolder, paneKey]);

  const handleClose = useCallback(() => {
    if (boundId) void terminalAPI.close(boundId).catch(() => undefined);
    onTerminalsChanged();
    onClosePane?.();
  }, [boundId, onTerminalsChanged, onClosePane]);

  if (!boundId || !boundFolder) {
    return (
      <div className="flex h-full min-h-[140px] flex-1 items-center justify-center">
        <PaneLoading label="Starting Herdr terminal" />
      </div>
    );
  }

  const liveState = live[boundId];
  const stateKind =
    liveState?.state === "blocked"
      ? "waiting"
      : liveState?.state === "working"
        ? "working"
        : "done";

  return (
    <div className="terminal-panel flex h-full min-h-0 flex-1 flex-col">
      {terminals.length > 1 ? (
        <div
          className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-charcoal-border px-2 py-1"
          onClick={(event) => event.stopPropagation()}
        >
          {terminals.map((term) => {
            const active = term.id === boundId;
            return (
              <button
                key={term.id}
                type="button"
                onClick={() => {
                  setBoundId(term.id);
                  setBoundFolder(term.folder);
                }}
                className={`inline-flex items-center gap-1.5 rounded px-2 py-0.5 text-xs transition-colors ${
                  active
                    ? "bg-row-active text-ink-bright font-medium"
                    : "text-ink-muted hover:bg-row-hover hover:text-ink"
                }`}
              >
                <TerminalIcon className="h-3 w-3 shrink-0" aria-hidden="true" />
                <span className="max-w-28 truncate">{term.title || shortFolder(term.folder)}</span>
              </button>
            );
          })}
          <span className="ml-auto flex items-center gap-1.5 pl-2">
            {liveState?.agent ? (
              <Text as="span" bare size="meta" tone="muted" className="font-mono">
                {liveState.agent}
              </Text>
            ) : null}
            <StateMark kind={stateKind} label={liveState?.state ?? "idle"} />
          </span>
        </div>
      ) : null}
      <div className="min-h-0 flex-1">
        <TerminalView key={boundId} id={boundId} cwd={boundFolder} onCloseTab={handleClose} />
      </div>
    </div>
  );
}
