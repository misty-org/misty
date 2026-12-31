import { useState } from "react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  FaceEdit,
  Input,
  MenuCheckItem,
  MenuTrigger,
  SettingsRow,
  SettingsSection,
  notify,
} from "@misty-ui/desktop";
import type { Space } from "@/features/spaces/api/dto/entities";
import { useSettingsDraft } from "@/features/spaces/components/SettingsDrafts";
import { SpaceAvatar } from "@/features/spaces/components/SpaceAvatar";
import { DeleteSpaceDialog } from "@/features/spaces/components/SpaceLifecycleDialogs";
import { useSpaceLifecycleActions } from "@/features/spaces/components/useSpaceLifecycleActions";
import { useSpacePictureEditor } from "@/features/spaces/components/UseSpacePictureEditor";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { canDeleteSpace, canEditSpace } from "@misty/work/spaces/spaceSettingsPages";

export function SpaceGeneralSection({ space }: { space: Space }) {
  if (!canEditSpace(space)) return null;
  return (
    <SettingsSection data-space-settings="overview">
      <NameRow space={space} />
      <PictureRow space={space} />
      <TrashRetentionRow space={space} />
    </SettingsSection>
  );
}

export function SpaceDangerSection({ space }: { space: Space }) {
  const controller = useSpaceLifecycleActions(space.id);
  if (!canDeleteSpace(space)) return null;
  return (
    <SettingsSection title="Danger zone">
      <SettingsRow label="Delete Space">
        <Button
          variant="danger"
          onClick={() => {
            controller.clearError();
            controller.setDeleteConfirmation("");
            controller.setDeleteOpen(true);
          }}
        >
          Delete
        </Button>
      </SettingsRow>
      <DeleteSpaceDialog spaceName={space.name} controller={controller} />
    </SettingsSection>
  );
}

function PictureRow({ space }: { space: Space }) {
  const editor = useSpacePictureEditor(space);
  return (
    <SettingsRow label="Picture">
      <span className="relative inline-flex">
        <SpaceAvatar space={space} className="size-10" />
        <FaceEdit onEdit={editor.open} label="Edit Space picture" shape="tile" />
      </span>
      {editor.dialog}
    </SettingsRow>
  );
}

function TrashRetentionRow({ space }: { space: Space }) {
  const setTrashRetention = useSpacesStore((state) => state.setTrashRetention);
  const [busy, setBusy] = useState(false);
  const days = space.trash_retention_days ?? 30;
  const pick = async (next: number) => {
    if (next === days) return;
    setBusy(true);
    try {
      await setTrashRetention(space.id, next);
      notify({ message: `Trash retention updated to ${next} days.` });
    } catch (cause) {
      notify({
        message:
          cause instanceof Error && cause.message
            ? cause.message
            : "Could not update Trash retention.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };
  return (
    <SettingsRow
      label="Library Trash retention"
      description="How long deleted Library documents stay recoverable in Trash"
    >
      <DropdownMenu>
        <MenuTrigger label="Trash retention" value={`${days} days`} disabled={busy} />
        <DropdownMenuContent align="end">
          {([7, 14, 30, 60, 90] as const).map((option) => (
            <MenuCheckItem
              key={option}
              label={`${option} days`}
              checked={option === days}
              closeOnSelect
              onCheckedChange={() => void pick(option)}
            />
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </SettingsRow>
  );
}

function NameRow({ space }: { space: Space }) {
  const renameSpace = useSpacesStore((state) => state.renameSpace);
  const name = useSettingsDraft({
    id: "space-name",
    value: space.name,
    onSave: (next) => renameSpace(space.id, next.slice(0, 64)),
  });
  return (
    <SettingsRow label="Name">
      <Input
        aria-label="Space name"
        className="w-60"
        maxLength={64}
        value={name.value}
        onChange={(event) => name.change(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") name.submit();
        }}
      />
    </SettingsRow>
  );
}
