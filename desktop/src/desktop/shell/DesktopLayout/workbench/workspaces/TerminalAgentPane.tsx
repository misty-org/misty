import type { ReactNode } from "react";
import { EmptyState, notify } from "@misty/ui";
import { SquareTerminal } from "lucide-react";
import { pasteIntoTerminal } from "@/features/agents";
import { showAgentTerminal } from "./agent_terminal";
import { PendingPromptBar } from "./PendingPromptBar";

/**
 * A tab that is the agent's own CLI instead of a chat: its terminal, filling the tab. Where the
 * page shows that terminal somewhere else (the Editor's own block), a note points there.
 */
export function TerminalAgentPane({
  name,
  target,
  terminal,
  prompt,
  onDone,
}: {
  name: string;
  target: string;
  /** The agent's terminal, when this page draws it in the tab. */
  terminal?: ReactNode;
  /** The message the agent was started with. The person pastes it once the agent is ready. */
  prompt: string | undefined;
  onDone(): void;
}) {
  const paste = () => {
    if (prompt && pasteIntoTerminal(target, prompt)) return onDone();
    if (!terminal) showAgentTerminal();
    notify({ message: `Wait until ${name} is ready in its terminal, then paste again.` });
  };
  return (
    <>
      {terminal ? (
        <div
          data-slot="agent-terminal-tab"
          className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
        >
          {terminal}
        </div>
      ) : (
        <EmptyState
          icon={SquareTerminal}
          title={`${name} works in its terminal`}
          action={{ label: "Open terminal", onClick: showAgentTerminal }}
        />
      )}
      {prompt ? (
        <PendingPromptBar
          prompt={prompt}
          sending={false}
          label="Paste"
          onSend={paste}
          onDismiss={onDone}
        />
      ) : null}
    </>
  );
}
