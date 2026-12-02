import type { MistyPickerSource } from "@/features/files";
import { FilePickDialog, type FileItem } from "@/features/spaces/file-manager";
import { localPath } from "@/features/spaces/file-manager/model";
import type { SpaceMessageArtifact } from "@/features/spaces/api/dto/entities";
import { ArtifactPickerDialog } from "@/features/spaces/artifacts/ArtifactPickerDialog";
import { MAX_CHAT_ATTACHMENTS } from "./chat_draft_constants";

export function SpaceChatPicker({
  spaceId,
  source,
  pendingAttachmentCount,
  canAttachArtifacts,
  canUploadAttachments,
  onClose,
  onChooseFiles,
  onChooseArtifacts,
}: {
  spaceId: string;
  source: MistyPickerSource;
  pendingAttachmentCount: number;
  canAttachArtifacts: boolean;
  canUploadAttachments: boolean;
  onClose: () => void;
  onChooseFiles: (paths: string[]) => void;
  onChooseArtifacts: (artifacts: SpaceMessageArtifact[]) => void;
}) {
  const room = Math.max(0, MAX_CHAT_ATTACHMENTS - pendingAttachmentCount);
  if (source === "space" && canAttachArtifacts)
    return (
      <ArtifactPickerDialog
        spaceId={spaceId}
        title="Add to this chat"
        multiple
        most={room}
        onPick={(artifacts) => {
          onClose();
          onChooseArtifacts(
            artifacts.map(({ id, name, mime, size, current_version }) => ({
              id,
              name,
              mime,
              size,
              current_version,
            })),
          );
        }}
        onCancel={onClose}
      />
    );
  const choose = (items: FileItem[]) => {
    if (items.length > room)
      throw new Error(
        room
          ? `Add up to ${room} more file${room === 1 ? "" : "s"} here.`
          : "This message is full.",
      );
    const paths: string[] = [];
    for (const item of items) {
      const path = localPath(item);
      if (!path) throw new Error(`${item.name} isn't on this computer.`);
      paths.push(path);
    }
    onClose();
    if (canUploadAttachments && paths.length) onChooseFiles(paths);
  };
  return (
    <FilePickDialog
      choice={{ title: "Add to this chat", multiple: true }}
      onPick={choose}
      onCancel={onClose}
    />
  );
}
