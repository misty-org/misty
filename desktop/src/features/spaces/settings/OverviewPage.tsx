import { Button, FaceEdit, Input, SettingsRow, SettingsSection } from "@misty/ui";
import type { Space } from "@/features/spaces/api/dto/entities";
import { useSettingsDraft } from "@/features/spaces/components/SettingsDrafts";
import { SpaceAvatar } from "@/features/spaces/components/SpaceAvatar";
import { DeleteSpaceDialog } from "@/features/spaces/components/SpaceLifecycleDialogs";
import { useSpaceLifecycleActions } from "@/features/spaces/components/use_space_lifecycle_actions";
import { useSpacePictureEditor } from "@/features/spaces/components/UseSpacePictureEditor";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { canDeleteSpace, canEditSpace } from "@misty/work/spaces/space_settings_pages";

export function SpaceGeneralSection({ space }: { space: Space }) {
  if (!canEditSpace(space)) return null;
  return (
    <SettingsSection data-space-settings="overview">
      <NameRow space={space} />
      <PictureRow space={space} />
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
