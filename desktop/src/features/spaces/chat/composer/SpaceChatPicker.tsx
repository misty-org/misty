import { notify } from "@misty-ui/desktop";
import { useEffect, useRef } from "react";
import type { MistyPickerSource } from "@/features/file-access";
import type { SpaceMessageArtifact } from "@/features/spaces/api/dto/entities";
import { ArtifactPickerDialog } from "@/features/spaces/artifacts/ArtifactPickerDialog";
import { pickPaths } from "@/shared/lib/filePick";
import { errorText } from "@/shared/lib/format";
import { MAX_CHAT_ATTACHMENTS } from "@misty/work/spaces/uploadLimits";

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
  return (
    <SystemFilePick
      room={room}
      canUploadAttachments={canUploadAttachments}
      onClose={onClose}
      onChooseFiles={onChooseFiles}
    />
  );
}

function roomMessage(room: number) {
  return room
    ? `Add up to ${room} more file${room === 1 ? "" : "s"} here.`
    : "This message is full.";
}

function SystemFilePick({
  room,
  canUploadAttachments,
  onClose,
  onChooseFiles,
}: {
  room: number;
  canUploadAttachments: boolean;
  onClose: () => void;
  onChooseFiles: (paths: string[]) => void;
}) {
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    void pickPaths({ title: "Add to this chat", multiple: true })
      .then((paths) => {
        onClose();
        if (paths.length > room) {
          notify({ message: roomMessage(room), tone: "error" });
          return;
        }
        if (canUploadAttachments && paths.length) onChooseFiles(paths);
      })
      .catch((cause: unknown) => {
        onClose();
        notify({ message: errorText(cause), tone: "error" });
      });
  }, [room, canUploadAttachments, onClose, onChooseFiles]);
  return null;
}
