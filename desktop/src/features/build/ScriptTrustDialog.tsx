import {
  Button,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Text,
} from "@misty-ui/desktop";

export interface ScriptTrustPrompt {
  repoPath: string;
  file: string;
  sha256: string;
  scriptName: string;
  command: string;
}

export function ScriptTrustDialog({
  prompt,
  busy = false,
  onCancel,
  onTrustAndRun,
}: {
  prompt: ScriptTrustPrompt | null;
  busy?: boolean;
  onCancel(): void;
  onTrustAndRun(): void;
}) {
  return (
    <Dialog open={Boolean(prompt)} onOpenChange={(open) => !open && !busy && onCancel()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Trust repository script?</DialogTitle>
        </DialogHeader>
        {prompt && (
          <DialogBody className="grid min-w-0 gap-3">
            <Text size="body" wrap>
              Running <strong>{prompt.scriptName}</strong> from {prompt.file} will execute a shell
              command inside {prompt.repoPath}. Trust is re-checked whenever this file changes.
            </Text>
            <CodeBlock code={prompt.command} wrap copy={false} />
            <Text size="meta" tone="muted" wrap>
              SHA-256: {prompt.sha256.slice(0, 16)}…
            </Text>
          </DialogBody>
        )}
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={onTrustAndRun}>
            Trust &amp; run
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
