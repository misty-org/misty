import { useEffect, useState } from "react";
import { EmptyState, ErrorState, PaneLoading } from "@misty-ui/desktop";
import { EmbeddedUniversalPreview, previewKind, type PreviewText } from "@/features/file-access";
import { ArchiveView } from "@/features/file-manager/views/ArchiveView";
import { mimeFromName } from "./fileMime";
import { thumbnailFor } from "@/features/file-manager/views/FileItems";
import { isArchive, messageOf } from "@/features/file-manager/format";
import { isOnlineOnly, localPath, type FileItem } from "@/features/file-manager/model";
import { sourceOf } from "@/features/file-manager/sources";

const HEAD_BYTES = 256 * 1024;
const DOCUMENT_MAX_BYTES = 50 * 1024 * 1024;

type Head =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "failed"; message: string }
  | { status: "ready"; text?: PreviewText };

function useHead(item: FileItem, wanted: "text" | "guess" | null): Head {
  const [head, setHead] = useState<Head>({ status: "idle" });
  const key = `${item.id}:${item.modifiedMs}`;
  useEffect(() => {
    const read = sourceOf(item).readHead;
    if (!wanted || !read) return setHead({ status: "idle" });
    let live = true;
    setHead({ status: "loading" });
    void read(item, HEAD_BYTES).then(
      (got) =>
        live &&
        setHead({
          status: "ready",
          text: got.binary ? undefined : { text: got.text, truncated: got.truncated },
        }),
      (cause) =>
        live &&
        setHead(
          wanted === "guess"
            ? { status: "ready" }
            : { status: "failed", message: messageOf(cause, "The file couldn't be read.") },
        ),
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, wanted]);
  return head;
}

/** What is only online waits for the person to ask, since previewing it downloads it. */
export function FilePreview({ item, compact = false }: { item: FileItem; compact?: boolean }) {
  const [asked, setAsked] = useState(false);
  if (asked || !isOnlineOnly(item)) {
    const archive = !item.folder && isArchive(item.name) ? localPath(item) : undefined;
    if (archive) return <ArchiveView path={archive} stamp={item.modifiedMs} />;
    return <ReadPreview item={item} compact={compact} />;
  }
  return item.source.kind === "disk" ? (
    <EmptyState
      title="Only online"
      line="Previewing it downloads it to this computer."
      explain
      action={{
        label: "Download and preview",
        variant: "secondary",
        onClick: () => setAsked(true),
      }}
    />
  ) : (
    <EmptyState title="Only online" line="There's no file here to preview." explain />
  );
}

function ReadPreview({ item, compact }: { item: FileItem; compact: boolean }) {
  const mime = mimeFromName(item.name);
  const kind = previewKind(item.name, mime);
  const packed = item.source.kind === "disk" && item.source.entry.kind === "package";
  // A name like Makefile or notes.lua says nothing, so its first bytes decide whether it is text.
  const head = useHead(
    item,
    kind === "text" ? "text" : kind === "other" && !packed ? "guess" : null,
  );
  const streamed =
    kind === "image" ||
    kind === "video" ||
    kind === "audio" ||
    kind === "pdf" ||
    (kind === "document" && item.size <= DOCUMENT_MAX_BYTES);
  const url = streamed ? (sourceOf(item).previewUrl(item) ?? "") : "";
  const placeholder = kind === "image" || kind === "video" ? thumbnailFor(item) : undefined;
  if (head.status === "loading") return <PaneLoading label={`Opening ${item.name}`} />;
  if (head.status === "failed")
    return <ErrorState inline title="This file couldn't be previewed" line={head.message} />;
  const text = head.status === "ready" ? head.text : undefined;
  return (
    <EmbeddedUniversalPreview
      name={item.name}
      mimeType={mime}
      url={url}
      placeholder={placeholder}
      text={text}
      compact={compact}
    />
  );
}
