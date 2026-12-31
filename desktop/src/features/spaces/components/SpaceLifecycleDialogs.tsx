import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  Text,
} from "@misty-ui/desktop";
import type { SpaceLifecycleActions } from "./useSpaceLifecycleActions";

export function DeleteSpaceDialog({
  spaceName,
  controller,
}: {
  spaceName: string;
  controller: SpaceLifecycleActions;
}) {
  const busy = controller.dangerBusy;
  const close = () => {
    if (busy) return;
    controller.setDeleteOpen(false);
    controller.setDeleteConfirmation("");
    controller.clearError();
  };
  return (
    <Dialog open={controller.deleteOpen} onOpenChange={(open) => !open && close()}>
      <DialogContent size="sm">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            void controller.submitDelete();
          }}
        >
          <DialogHeader>
            <DialogTitle>{`Delete ${spaceName}?`}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-4">
            <Text as="p" size="control" tone="muted" wrap>
              Its channels, chats, files and agents go for everyone. This can't be undone.
            </Text>
            <Field label="Type the Space's name" error={controller.error || undefined}>
              <Input
                autoFocus
                autoComplete="off"
                value={controller.deleteConfirmation}
                onChange={(event) => controller.setDeleteConfirmation(event.target.value)}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" size="lg" disabled={busy} onClick={close}>
              Cancel
            </Button>
            <Button
              type="submit"
              variant="danger"
              size="lg"
              disabled={busy || controller.deleteConfirmation !== spaceName}
            >
              Delete
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function LeaveSpaceDialog({
  spaceName,
  controller,
}: {
  spaceName: string;
  controller: SpaceLifecycleActions;
}) {
  const busy = controller.dangerBusy;
  const close = () => {
    if (busy) return;
    controller.setLeaveOpen(false);
    controller.clearError();
  };
  return (
    <Dialog open={controller.leaveOpen} onOpenChange={(open) => !open && close()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Leave ${spaceName}?`}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <Text as="p" size="control" tone="muted" wrap>
            Your workspaces in {spaceName} will be archived so you can still read them or restore
            them into another Space; folders on your computer stay untouched. Your single agent
            channels, private notes and files in it are deleted, and your direct chats there end,
            left with the other person. Someone has to invite you to come back.
          </Text>
          <FieldError message={controller.error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button
            variant="danger"
            size="lg"
            disabled={busy}
            onClick={() => void controller.submitLeave()}
          >
            Leave
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
