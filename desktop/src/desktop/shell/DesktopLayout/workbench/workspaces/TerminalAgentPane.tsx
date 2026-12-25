import type { ReactNode } from "react";
import { notify } from "@misty/ui";
import { pasteIntoTerminal } from "@/features/agents";
import { PendingPromptBar } from "./PendingPromptBar";

/** A tab that is the agent's own CLI instead of a chat: its terminal, filling the tab. */
export function TerminalAgentPane({
  name,
  target,
  terminal,
  prompt,
  onDone,
}: {
  name: string;
  target: string;
  terminal: ReactNode;
  /** The message the agent was started with. The person pastes it once the agent is ready. */
  prompt: string | undefined;
  onDone(): void;
}) {
  const paste = () => {
    if (prompt && pasteIntoTerminal(target, prompt)) return onDone();
    notify({ message: `Wait until ${name} is ready in its terminal, then paste again.` });
  };
  return (
    <>
      <div
        data-slot="agent-terminal-tab"
        className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
      >
        {terminal}
      </div>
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
