import { useState } from "react";
import { notify } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { MessageAttachment } from "@/features/spaces/api/dto/entities";

export function useAttachmentEdits(spaceId: string) {
  const [attachmentOverrides, setAttachmentOverrides] = useState<
    Record<string, Partial<MessageAttachment>>
  >({});

  const editAttachment = (
    attachment: MessageAttachment,
    patch: { alt_text?: string; spoiler?: boolean },
  ) => {
    const prevAlt = attachment.alt_text ?? "";
    const prevSpoiler = Boolean(attachment.spoiler);
    setAttachmentOverrides((prev) => ({
      ...prev,
      [attachment.id]: { ...prev[attachment.id], ...patch },
    }));
    void spacesAPI
      .updateAttachment(spaceId, attachment.id, patch)
      .then((saved) => {
        setAttachmentOverrides((prev) => ({ ...prev, [attachment.id]: saved }));
        notify({
          message: "Attachment details updated.",
          action: {
            label: "Undo",
            onSelect: () => {
              const undoPatch = { alt_text: prevAlt, spoiler: prevSpoiler };
              setAttachmentOverrides((prev) => ({
                ...prev,
                [attachment.id]: { ...prev[attachment.id], ...undoPatch },
              }));
              void spacesAPI
                .updateAttachment(spaceId, attachment.id, undoPatch)
                .catch(() =>
                  notify({ message: "Could not undo attachment update.", tone: "error" }),
                );
            },
          },
        });
      })
      .catch((error) => {
        setAttachmentOverrides((prev) => {
          const next = { ...prev };
          delete next[attachment.id];
          return next;
        });
        notify({
          message: error instanceof Error ? error.message : "Could not update attachment.",
          tone: "error",
        });
      });
  };

  return { attachmentOverrides, editAttachment };
}
