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
  OptionSelect,
  Text,
  cn,
} from "@misty-ui/desktop";
import type { SpaceTemplateId } from "@/features/spaces/api/dto/entities";
import { avatarColorClass, avatarInkClass } from "@/shared/lib/avatarPalette";
import { spaceInitials } from "@/features/spaces/components/SpaceAvatar";
import { JoinWithInvite } from "./JoinWithInvite";
import { CreateSpaceInvitePeople } from "./CreateSpaceInvitePeople";
import type { useCreateSpaceDialog } from "./useCreateSpaceDialog";

const TEMPLATE_OPTIONS: Array<{ value: SpaceTemplateId; label: string; hint: string }> = [
  { value: "", label: "Blank", hint: "Starts with #general only." },
  {
    value: "engineering",
    label: "Engineering",
    hint: "Adds #announcements, #architecture, #releases, #bugs forum, #standup voice, and Maintainer/Engineer roles.",
  },
  {
    value: "product",
    label: "Product",
    hint: "Adds #announcements, #roadmap, #feedback forum, #launches, #weekly-sync voice, and Product lead/Contributor roles.",
  },
  {
    value: "design",
    label: "Design",
    hint: "Adds #announcements, #critique forum, #design-system, #inspiration, #studio voice, and Design lead/Designer roles.",
  },
  {
    value: "small_team",
    label: "Small team",
    hint: "Adds #announcements, #updates, #random, #hangout voice, and Lead/Member roles.",
  },
];

export function CreateSpaceDialog({ dialog }: { dialog: ReturnType<typeof useCreateSpaceDialog> }) {
  const activeTemplate =
    TEMPLATE_OPTIONS.find((item) => item.value === dialog.template) ?? TEMPLATE_OPTIONS[0]!;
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

            <Field label="Starter template" hint={activeTemplate.hint}>
              <OptionSelect
                value={dialog.template}
                disabled={dialog.creating}
                onValueChange={(value) => dialog.setTemplate(value as SpaceTemplateId)}
                options={TEMPLATE_OPTIONS.map((item) => ({
                  value: item.value,
                  label: item.label,
                }))}
              />
            </Field>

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
