import { formatBytes } from "@shared/lib/format";
import { FileText, ImageIcon } from "lucide-react";
import { useState } from "react";
import type { MistyImageAttachment } from "@misty/agent-kit/conversation/conversationTypes";
import { ComposerImageGallery, PlaceholderIcon, Pressable, Surface, Text } from "@misty-ui/desktop";

const isPicture = (file: MistyImageAttachment) =>
  Boolean(file.id) && file.mimeType.startsWith("image/");

const source = (file: MistyImageAttachment) =>
  /^(?:blob:|data:image\/(?:png|jpeg|webp);base64,)/i.test(file.previewUrl) ? file.previewUrl : "";

export function MistyMessageAttachments({
  attachments: files = [],
}: {
  attachments?: MistyImageAttachment[];
}) {
  const [selected, select] = useState<string>();
  if (!files.length) return null;
  return (
    <div className="mb-2 grid max-w-105 grid-cols-2 gap-1.5 first:mt-0">
      {files.map((file, index) => {
        if (!isPicture(file))
          return (
            <Surface
              key={file.id || index}
              tone="well"
              radius="lg"
              className="col-span-2 flex min-w-0 items-center gap-2 p-2"
            >
              <FileText aria-hidden className="shrink-0" />
              <Text full size="meta">
                {file.name}
              </Text>
              <Text size="caption" tone="muted" className="shrink-0">
                {formatBytes(file.byteSize)}
              </Text>
            </Surface>
          );
        const url = source(file);
        return url ? (
          <Pressable
            key={file.id}
            aria-label={"Preview " + file.name}
            aria-haspopup="dialog"
            className="min-w-0 overflow-hidden rounded-xl border hover:opacity-85 focus-visible:opacity-75"
            onClick={() => select(file.id)}
          >
            <img src={url} alt={file.name} className="max-h-64 min-h-24 w-full object-cover" />
          </Pressable>
        ) : (
          <Surface
            key={file.id}
            as="span"
            tone="well"
            radius="xl"
            className="grid min-h-24 place-items-center"
          >
            <PlaceholderIcon icon={ImageIcon} />
          </Surface>
        );
      })}
      {selected && (
        <ComposerImageGallery
          selectedId={selected}
          images={files
            .filter((file) => isPicture(file) && source(file))
            .map((file) => ({
              id: file.id,
              src: source(file),
              name: file.name,
              details: formatBytes(file.byteSize),
            }))}
          onSelect={select}
          onClose={() => select(undefined)}
        />
      )}
    </div>
  );
}
