import { UserPlus, X } from "lucide-react";
import { useCallback, useState } from "react";

import { Button, IconButton, Surface, Text } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { SpaceDialogs, type SpaceDialog } from "./space-row/SpaceDialogs";

export function SpaceSetupCards({
  spaceId,
  isOwner,
  showInvitation = false,
  dismissible = false,
}: {
  spaceId: string;
  isOwner: boolean;
  showInvitation?: boolean;
  dismissible?: boolean;
}) {
  const [dismissed, setDismissed] = useState(false);
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const close = useCallback(() => setDialog(null), []);
  if (dismissed || !showInvitation || !isOwner || !space) return null;

  return (
    <Surface tone="faint" radius="xl" className="mx-4 mt-3 grid gap-3 overflow-hidden p-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <Text as="p" size="control" tone="default" weight="medium" wrap className="m-0">
            Your Space is ready
          </Text>
          <Text as="p" size="meta" tone="muted" wrap className="mb-0 mt-1">
            Invite someone to chat, write docs, draw and share files here, with their agents.
          </Text>
        </div>
        {dismissible ? (
          <IconButton label="Dismiss setup" onClick={() => setDismissed(true)}>
            <X />
          </IconButton>
        ) : null}
      </div>
      <div className="flex gap-2">
        <Button variant="secondary" icon={UserPlus} onClick={() => setDialog("invite")}>
          Invite people
        </Button>
      </div>
      <SpaceDialogs space={space} open={dialog} onClose={close} />
    </Surface>
  );
}
