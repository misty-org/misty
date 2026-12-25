import {
  Avatar,
  AvatarFallback,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Text,
  cn,
} from "@misty/ui";
import { avatarColorClass, avatarInkClass } from "@/shared/lib/avatar_palette";
import { spaceInitials } from "@/features/spaces/components/SpaceAvatar";
import { JoinWithInvite } from "./JoinWithInvite";
import { CreateSpaceInvitePeople } from "./CreateSpaceInvitePeople";
import type { useCreateSpaceDialog } from "./use_create_space_dialog";

export function CreateSpaceDialog({ dialog }: { dialog: ReturnType<typeof useCreateSpaceDialog> }) {
  return (
    <Dialog
      open={dialog.open}
      onOpenChange={(open) => (open ? dialog.setOpen(true) : dialog.close())}
    >
      <DialogContent aria-describedby={undefined} size="sm">
        <form className="contents" onSubmit={(event) => void dialog.submit(event)}>
          <DialogHeader>
            <DialogTitle>Create a Space</DialogTitle>
            <Text as="p" tone="muted" wrap className="m-0">
              Invited to one already? <JoinWithInvite inline onJoin={dialog.close} />
            </Text>
          </DialogHeader>

          <DialogBody className="grid gap-5">
            <div className="flex items-start gap-3">
              <Avatar shape="tile" className="size-12 shrink-0" aria-hidden="true">
                <AvatarFallback
                  className={cn(avatarColorClass(dialog.name || "new-space"), avatarInkClass)}
                >
                  {spaceInitials(dialog.name)}
                </AvatarFallback>
              </Avatar>
              <Field
                label="Name"
                className="min-w-0 flex-1"
                error={dialog.createError || undefined}
              >
                <Input
                  autoFocus
                  value={dialog.name}
                  maxLength={64}
                  placeholder="Design team"
                  disabled={dialog.creating}
                  onChange={(event) => dialog.setName(event.target.value)}
                />
              </Field>
            </div>

            <CreateSpaceInvitePeople
              people={dialog.people}
              invites={dialog.invites}
              draft={dialog.inviteDraft}
              error={dialog.inviteError}
              disabled={dialog.creating}
              onChange={dialog.setInvites}
              onDraft={dialog.setInviteDraft}
            />
          </DialogBody>

          <DialogFooter>
            <Button variant="quiet" disabled={dialog.creating} onClick={dialog.close}>
              Cancel
            </Button>
            <Button
              type="submit"
              variant="primary"
              disabled={!dialog.name.trim() || dialog.creating}
            >
              Create
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
