import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Mark,
  Text,
  hasMark,
} from "@misty-ui/desktop";
import { ExtensionDetails, type ExtensionDetailsProps } from "./ExtensionDetails";

/** An extension in a window of its own, where no panel can be docked. */
export function ExtensionDetailDialog({
  item,
  busy,
  readOnly,
  onClose,
  ...access
}: ExtensionDetailsProps & { onClose: () => void }) {
  const showMark = Boolean(item.mark && hasMark(item.mark));
  const canInstall = !readOnly && !item.installed && item.onPrimaryAction;
  const canUpdate = !readOnly && item.hasUpdate && item.onUpdate;

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size={item.kind === "skill" ? "lg" : "md"} layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            {showMark ? <Mark of={item.mark!} /> : null}
            <DialogTitle>{item.name}</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {item.description ? (
            <Text size="meta" tone="muted" wrap>
              {item.description}
            </Text>
          ) : null}

          {item.signIn ? (
            <Text size="meta" tone={item.signIn.problem ? "danger" : "muted"} wrap>
              {item.signIn.problem ?? "Finish signing in, in the browser on that computer."}
            </Text>
          ) : null}

          <ExtensionDetails item={item} busy={busy} readOnly={readOnly} {...access} />
        </DialogBody>
        <DialogFooter
          start={
            item.installed && item.onUninstall && !item.builtin && !readOnly ? (
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => {
                  void item.onUninstall?.();
                  onClose();
                }}
              >
                {item.connected ? "Disconnect" : "Uninstall"}
              </Button>
            ) : null
          }
        >
          {canInstall || canUpdate ? (
            <Button variant="quiet" onClick={onClose}>
              Close
            </Button>
          ) : null}
          {canInstall ? (
            <Button
              variant="primary"
              disabled={busy || item.securityVerdict === "blocked"}
              onClick={() => {
                void item.onPrimaryAction?.();
                onClose();
              }}
            >
              {item.url ? "Connect" : "Install"}
            </Button>
          ) : canUpdate ? (
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => {
                void item.onUpdate?.();
                onClose();
              }}
            >
              Update
            </Button>
          ) : (
            <Button variant="primary" onClick={onClose}>
              Done
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
