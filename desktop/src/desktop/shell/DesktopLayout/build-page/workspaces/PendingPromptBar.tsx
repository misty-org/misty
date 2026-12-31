import { Copy, Send, X } from "lucide-react";
import { Button, FramedBar, IconButton, Text, notify } from "@misty-ui/desktop";

/** A prompt still waiting to reach its agent, with what can be done about it. */
export function PendingPromptBar({
  prompt,
  sending,
  label = "Send",
  onSend,
  onDismiss,
}: {
  prompt: string;
  sending: boolean;
  label?: string;
  onSend(): void;
  onDismiss(): void;
}) {
  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(prompt);
      notify({ message: "Copied prompt." });
    } catch {
      notify({ tone: "error", message: "Couldn’t copy this prompt." });
    }
  }

  return (
    <FramedBar
      size="tools"
      aria-label="Pending prompt"
      start={
        <Text size="meta" tone="muted" className="min-w-0">
          {prompt}
        </Text>
      }
    >
      <Button size="sm" variant="primary" icon={Send} disabled={sending} onClick={onSend}>
        {label}
      </Button>
      <IconButton label="Copy prompt" onClick={() => void copyPrompt()}>
        <Copy />
      </IconButton>
      <IconButton label="Dismiss prompt" onClick={onDismiss}>
        <X />
      </IconButton>
    </FramedBar>
  );
}
