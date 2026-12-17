import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Text,
} from "@misty/ui";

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
              Running <strong>{prompt.scriptName}</strong> from{" "}
              <code>{prompt.file}</code> will execute a shell command inside{" "}
              <code>{prompt.repoPath}</code>. Trust is re-checked whenever this file changes.
            </Text>
            <pre className="overflow-x-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface-sunk)] px-3 py-2 font-mono text-[12px] text-[var(--fg)]">
              {prompt.command}
            </pre>
            <Text size="meta" tone="muted" className="font-mono" wrap>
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
