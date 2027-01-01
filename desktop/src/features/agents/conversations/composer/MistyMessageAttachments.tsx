import { readAPIAccountId, readAPISessionGeneration } from "@api/client/session";
import { readAgentsImage } from "@features/agents/agentsRuntime";
import { formatBytes } from "@shared/lib/format";
import { FileText, ImageIcon } from "lucide-react";
import { useEffect, useState } from "react";
import type { MistyImageAttachment } from "@misty/agent-kit/conversation/conversationTypes";
import { ComposerImageGallery, PlaceholderIcon, Pressable, Surface, Text } from "@misty-ui/desktop";

const MOST_KEPT = 200;
const owner = () => JSON.stringify([readAPIAccountId(), readAPISessionGeneration()]);
type Entry = { url?: string; reading: Promise<string> };
const kept = new Map<string, Entry>();
let keptBy = "";

function keptPicture(id: string, session: string): Promise<string> {
  if (session !== owner()) return Promise.reject(new Error("The account changed."));
  if (keptBy !== session) {
    for (const entry of kept.values()) if (entry.url) URL.revokeObjectURL(entry.url);
    kept.clear();
    keptBy = session;
  }
  const known = kept.get(id);
  if (known) {
    kept.delete(id);
    kept.set(id, known);
    return known.reading;
  }
  const entry: Entry = {
    reading: readAgentsImage(id).then((blob) => {
      if (session !== owner()) throw new Error("The account changed.");
      entry.url = URL.createObjectURL(blob);
      if (kept.get(id) !== entry) URL.revokeObjectURL(entry.url);
      return entry.url;
    }),
  };
  entry.reading.catch(() => {
    if (kept.get(id) === entry) kept.delete(id);
  });
  kept.set(id, entry);
  for (const [oldest, gone] of kept) {
    if (kept.size <= MOST_KEPT) break;
    kept.delete(oldest);
    if (gone.url) URL.revokeObjectURL(gone.url);
  }
  return entry.reading;
}

export function MistyMessageAttachments({
  attachments = [],
}: {
  attachments?: MistyImageAttachment[];
}) {
  if (!attachments.length) return null;
  const session = owner();
  return <MessageFiles key={session} session={session} files={attachments} />;
}

const isPicture = (file: MistyImageAttachment) =>
  Boolean(file.id) && file.mimeType.startsWith("image/");

function inlineSource(file: MistyImageAttachment) {
  return /^(?:blob:|data:image\/(?:png|jpeg|webp);base64,)/i.test(file.previewUrl)
    ? file.previewUrl
    : "";
}

function MessageFiles({ session, files }: { session: string; files: MistyImageAttachment[] }) {
  const [selected, select] = useState<string>();
  const [sources, setSources] = useState<Map<string, string>>(() => new Map());
  const source = (file: MistyImageAttachment) =>
    sources.get(file.id) ??
    (inlineSource(file) || (keptBy === session && kept.get(file.id)?.url) || "");
  useEffect(() => {
    let active = true;
    for (const file of files) {
      if (!isPicture(file) || inlineSource(file)) continue;
      void keptPicture(file.id, session)
        .then((url) => {
          if (active && owner() === session)
            setSources((current) => new Map(current).set(file.id, url));
        })
        .catch(() => undefined);
    }
    return () => {
      active = false;
    };
  }, [files, session]);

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
