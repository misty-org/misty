import { ConfirmDeleteDialog } from "@misty-ui/desktop";

/** Asks before a terminal and what runs in it stop. */
export function KillTerminalDialog({
  title,
  open,
  onClose,
  onKill,
}: {
  title?: string;
  open: boolean;
  onClose(): void;
  onKill(): Promise<void>;
}) {
  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
      title={`Kill "${title ?? "terminal"}"?`}
      what="Its shell and anything running in it stop now. This can't be undone."
      confirmLabel="Kill"
      onConfirm={async () => {
        await onKill();
        onClose();
      }}
    />
  );
}
