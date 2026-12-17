import { Terminal as TerminalIcon } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button, EmptyState, OverflowFadeText, PaneLoading, StateMark, Text } from "@misty/ui";
import {
  ModeTerminal,
  TerminalView,
  terminalAPI,
  useChatFolder,
  useTerminalLive,
  type KeptTerminal,
} from "@/features/agents";

function shortFolder(folder: string): string {
  return folder.split(/[\\/]/).filter(Boolean).pop() || folder || "Shell";
}

type Props = {
  paneKey: string;
  scope: string;
  conversationId: string;
  initialTerminalId?: string;
  initialFolder?: string;
  terminals: KeptTerminal[];
  onTerminalsChanged: () => void;
  onClosePane?: () => void;
};

export function HubTerminalPane(props: Props) {
  // Restoring a layout must never retain another Space's previous binding.
  const { scope, conversationId, paneKey, initialTerminalId, initialFolder } = props;
  return (
    <TerminalBinding
      key={JSON.stringify([scope, conversationId, paneKey, initialTerminalId, initialFolder])}
      {...props}
    />
  );
}

type Binding = { id: string; folder: string; kind: "attach" | "ask" | "open" };
function kept(term: KeptTerminal): Binding {
  return { id: term.id, folder: term.folder, kind: term.shown && term.running ? "attach" : "ask" };
}

function TerminalBinding({
  paneKey,
  scope,
  conversationId,
  initialTerminalId,
  initialFolder,
  terminals,
  onTerminalsChanged,
  onClosePane,
}: Props) {
  const { folder: chatFolder, loaded, failed } = useChatFolder(conversationId);
  const live = useTerminalLive((state) => state.byId);
  const [binding, setBinding] = useState<Binding>();
  const [showMode, setShowMode] = useState(false);
  const [gone, setGone] = useState(false);
  // Saved layout data is only a hint. Require a matching entry from the
  // local host before attaching, and never create a shell for a stale link.
  const saved = initialTerminalId
    ? terminals.find(
        (term) =>
          term.id === initialTerminalId &&
          term.folder &&
          (!initialFolder || term.folder === initialFolder),
      )
    : undefined;
  useEffect(() => {
    if (binding || showMode || gone) return;
    if (initialTerminalId) {
      if (saved) setBinding(kept(saved));
      return;
    }
    if (!loaded || !chatFolder) return;
    const current = terminals.find((term) => term.folder === chatFolder && term.running);
    setBinding(
      current
        ? kept(current)
        : {
            id: "hub-" + paneKey + "-" + crypto.randomUUID().slice(0, 8),
            folder: chatFolder,
            kind: "open",
          },
    );
  }, [binding, showMode, gone, initialTerminalId, saved, loaded, chatFolder, terminals, paneKey]);
  const handleClose = useCallback(() => {
    if (binding) void terminalAPI.close(binding.id).catch(() => undefined);
    onTerminalsChanged();
    onClosePane?.();
  }, [binding, onTerminalsChanged, onClosePane]);
  if (showMode || (!initialTerminalId && !binding && (loaded || failed) && !chatFolder)) {
    return <ModeTerminal scope={scope} />;
  }
  const missingChoice =
    binding?.kind === "ask" &&
    !terminals.some((term) => term.id === binding.id && term.folder === binding.folder);
  if (gone || missingChoice || (!binding && initialTerminalId && !saved)) {
    return (
      <EmptyState
        title="This shell is unavailable"
        action={{ label: "Show Terminal", onClick: () => setShowMode(true) }}
      />
    );
  }
  if (!binding) return <PaneLoading label="Finding the local shell" />;
  const { id: boundId, folder: boundFolder } = binding;
  if (binding.kind === "ask") {
    return (
      <EmptyState
        title={"Open shell in " + shortFolder(boundFolder) + "?"}
        explain
        line="If the previous shell has ended, Misty starts a new one here."
        action={{ label: "Open shell", onClick: () => setBinding({ ...binding, kind: "open" }) }}
      />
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
          className="flex shrink-0 items-center gap-1 overflow-x-auto px-2 py-1"
          onClick={(event) => event.stopPropagation()}
        >
          {terminals.map((term) => {
            const active = term.id === boundId;
            return (
              <Button
                key={term.id}
                variant={active ? "secondary" : "quiet"}
                size="sm"
                icon={TerminalIcon}
                aria-pressed={active}
                onClick={() => {
                  if (!active) setBinding(kept(term));
                }}
              >
                <OverflowFadeText full className="max-w-28">
                  {term.title || shortFolder(term.folder)}
                </OverflowFadeText>
              </Button>
            );
          })}
          <span className="ml-auto flex items-center gap-1.5 pl-2">
            {liveState?.agent ? (
              <Text as="span" bare size="meta" tone="muted">
                {liveState.agent}
              </Text>
            ) : null}
            <StateMark kind={stateKind} label={liveState?.state ?? "idle"} />
          </span>
        </div>
      ) : null}
      <div className="min-h-0 flex-1">
        <TerminalView
          key={boundId}
          id={boundId}
          cwd={boundFolder}
          onCloseTab={handleClose}
          attachOnly={binding.kind === "attach"}
          onGone={() => {
            setGone(true);
            onTerminalsChanged();
          }}
        />
      </div>
    </div>
  );
}
