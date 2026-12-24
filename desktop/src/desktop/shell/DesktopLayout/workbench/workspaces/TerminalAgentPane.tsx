import { EmptyState, notify } from "@misty/ui";
import { SquareTerminal } from "lucide-react";
import { pasteIntoTerminal } from "@/features/agents";
import { showAgentTerminal } from "./agent_terminal";
import { PendingPromptBar } from "./PendingPromptBar";

/** What stands in for the chat of an agent that works only in its own terminal. */
export function TerminalAgentPane({
  name,
  target,
  prompt,
  onDone,
}: {
  name: string;
  target: string;
  /** The message the agent was started with. The person pastes it once the agent is ready. */
  prompt: string | undefined;
  onDone(): void;
}) {
  const paste = () => {
    if (prompt && pasteIntoTerminal(target, prompt)) return onDone();
    showAgentTerminal();
    notify({ message: `Wait until ${name} is ready in its terminal, then paste again.` });
  };
  return (
    <>
      <EmptyState
        icon={SquareTerminal}
        title={`${name} works in its terminal`}
        action={{ label: "Open terminal", onClick: showAgentTerminal }}
      />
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
