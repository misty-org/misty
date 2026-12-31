import { useEffect, useMemo, useState, type ReactNode } from "react";
import { spacesAPI } from "@/features/spaces/api/api";
import type { MessageAttachment, SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  AttachmentDetailsPopover,
  Button,
  ChatAudioCard,
  ChatFileCard,
  ChatImageGrid,
  ChatImageLightbox,
  ChatImageTile,
  ChatPdfPreviewCard,
  ChatTextPreviewCard,
  ChatVideoCard,
  notify,
  type ChatLightboxItem,
} from "@misty-ui/desktop";
import {
  attachmentExtension,
  classifyAttachment,
  formatAttachmentSize,
} from "@misty/work/spaces/attachmentKinds";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { FileNameIcon } from "@/features/file-access";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifactsRoute";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/useSpaceArtifacts";
import { loadAttachmentBlob, useAttachmentBlob } from "./attachmentBlobCache";
import { analyzeSensitiveImage, useSensitiveImageBlur } from "@/shared/lib/sensitiveImageFilter";
import { VoiceMessagePlayer } from "./VoiceMessagePlayer";
import { useAttachmentEdits } from "./useAttachmentEdits";

const MAX_TEXT_PREVIEW_BYTES = 256 * 1024;
const MAX_SNIPPET_LINES = 12;

interface MessageAttachmentsProps {
  message: SpaceMessage;
  spaceId: string;
  canEditAttachments?: boolean;
  renderAttachmentActions?: (attachment: MessageAttachment) => ReactNode;
}

export function MessageAttachments(props: MessageAttachmentsProps) {
  const { message, spaceId, canEditAttachments } = props;
  const { attachmentOverrides, editAttachment } = useAttachmentEdits(spaceId);

  const renderActions = (attachment: MessageAttachment, overlay?: boolean): ReactNode => {
    const custom = props.renderAttachmentActions?.(attachment);
    if (!canEditAttachments) return custom;
    return (
      <>
        {custom}
        <AttachmentDetailsPopover
          name={attachment.display_name}
          altText={attachment.alt_text}
          spoiler={attachment.spoiler}
          triggerVariant={overlay ? "overlay" : "quiet"}
          onChange={(patch) => editAttachment(attachment, patch)}
        />
      </>
    );
  };

  const known = useSpaceArtifacts(spaceId).artifacts;
  const artifacts = (message.artifacts ?? []).map((artifact) => ({
    id: artifact.id,
    name: artifact.name ?? known.find((each) => each.id === artifact.id)?.name ?? "Artifact",
  }));

  const attachments = useMemo(
    () =>
      (message.attachments ?? []).map((item) =>
        attachmentOverrides[item.id] ? { ...item, ...attachmentOverrides[item.id] } : item,
      ),
    [message.attachments, attachmentOverrides],
  );
  const classified = useMemo(
    () =>
      attachments.map((attachment) => ({
        attachment,
        kind: classifyAttachment(attachment.display_name, attachment.mime_type),
      })),
    [attachments],
  );
  const visualAttachments = useMemo(
    () => classified.filter((item) => item.kind === "image" || item.kind === "gif"),
    [classified],
  );
  const nonVisualAttachments = useMemo(
    () => classified.filter((item) => item.kind !== "image" && item.kind !== "gif"),
    [classified],
  );

  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);
  const [lightboxUrls, setLightboxUrls] = useState<Record<string, { url: string; blob: Blob }>>({});

  useEffect(() => {
    if (lightboxIndex === null) return;
    let active = true;
    for (const { attachment } of visualAttachments) {
      if (lightboxUrls[attachment.id]) continue;
      void loadAttachmentBlob(spaceId, attachment.id)
        .then((entry) => {
          if (active) {
            setLightboxUrls((prev) => ({
              ...prev,
              [attachment.id]: { url: entry.url, blob: entry.blob },
            }));
          }
        })
        .catch(() => undefined);
    }
    return () => {
      active = false;
    };
  }, [lightboxIndex, spaceId, visualAttachments, lightboxUrls]);

  const lightboxItems: ChatLightboxItem[] = useMemo(
    () =>
      visualAttachments.map(({ attachment }) => {
        const loaded = lightboxUrls[attachment.id];
        return {
          id: attachment.id,
          name: attachment.display_name,
          altText: attachment.alt_text,
          url: loaded?.url,
          onDownload: () =>
            void spacesAPI.downloadAttachment(spaceId, attachment.id, attachment.display_name),
          onCopy: loaded?.blob
            ? () => {
                void copyImageBlob(loaded.blob)
                  .then(() => notify({ message: "Image copied." }))
                  .catch(() =>
                    notify({ message: "Could not copy image to clipboard.", tone: "error" }),
                  );
              }
            : undefined,
        };
      }),
    [visualAttachments, lightboxUrls, spaceId],
  );

  return (
    <>
      {artifacts.length > 0 ? (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {artifacts.map((artifact) => (
            <Button
              variant="secondary"
              size="sm"
              type="button"
              key={artifact.id}
              icon={<FileNameIcon name={artifact.name} />}
              onClick={() => requestOpenRoute(spaceArtifactsPath(spaceId, artifact.id))}
            >
              {artifact.name}
            </Button>
          ))}
        </div>
      ) : null}

      {visualAttachments.length > 0 ? (
        <ChatImageGrid count={visualAttachments.length}>
          {visualAttachments.map(({ attachment, kind }, index) => (
            <ImageAttachmentTile
              key={attachment.id}
              spaceId={spaceId}
              attachment={attachment}
              isGif={kind === "gif"}
              compact={visualAttachments.length > 1}
              onOpen={(loaded) => {
                if (loaded) {
                  setLightboxUrls((prev) => ({ ...prev, [attachment.id]: loaded }));
                }
                setLightboxIndex(index);
              }}
              actions={renderActions(attachment, true)}
            />
          ))}
        </ChatImageGrid>
      ) : null}

      {nonVisualAttachments.length > 0 ? (
        <div className="mt-1.5 flex w-full flex-col items-start gap-1.5">
          {nonVisualAttachments.map(({ attachment, kind }) => {
            const download = () =>
              void spacesAPI.downloadAttachment(spaceId, attachment.id, attachment.display_name);
            const sizeLabel = formatAttachmentSize(attachment.size_bytes);
            const actions = renderActions(attachment, false);
            if (kind === "video") {
              return (
                <VideoAttachment
                  key={attachment.id}
                  spaceId={spaceId}
                  attachment={attachment}
                  sizeLabel={sizeLabel}
                  onDownload={download}
                  actions={actions}
                />
              );
            }
            if (kind === "audio") {
              return (
                <AudioAttachment
                  key={attachment.id}
                  spaceId={spaceId}
                  attachment={attachment}
                  sizeLabel={sizeLabel}
                  onDownload={download}
                  actions={actions}
                />
              );
            }
            if (kind === "pdf") {
              return (
                <PdfAttachment
                  key={attachment.id}
                  spaceId={spaceId}
                  attachment={attachment}
                  sizeLabel={sizeLabel}
                  onDownload={download}
                  actions={actions}
                />
              );
            }
            if (kind === "text") {
              return (
                <TextAttachment
                  key={attachment.id}
                  spaceId={spaceId}
                  attachment={attachment}
                  sizeLabel={sizeLabel}
                  onDownload={download}
                  actions={actions}
                />
              );
            }
            return (
              <ChatFileCard
                key={attachment.id}
                name={attachment.display_name}
                sizeLabel={sizeLabel}
                icon={<FileNameIcon name={attachment.display_name} />}
                spoiler={attachment.spoiler}
                onDownload={download}
                actions={actions}
              />
            );
          })}
        </div>
      ) : null}

      <ChatImageLightbox
        open={lightboxIndex !== null}
        items={lightboxItems}
        index={lightboxIndex ?? 0}
        onIndexChange={setLightboxIndex}
        onOpenChange={(open) => {
          if (!open) setLightboxIndex(null);
        }}
      />
    </>
  );
}

function ImageAttachmentTile(props: {
  spaceId: string;
  attachment: MessageAttachment;
  isGif: boolean;
  compact: boolean;
  onOpen(loaded?: { url: string; blob: Blob }): void;
  actions?: ReactNode;
}) {
  const { url, blob, loading, error, retry } = useAttachmentBlob(
    props.spaceId,
    props.attachment.id,
    true,
  );
  const blurSensitive = useSensitiveImageBlur((state) => state.value);
  const [sensitiveFlagged, setSensitiveFlagged] = useState(false);

  useEffect(() => {
    if (!url || props.attachment.spoiler || !blurSensitive) {
      setSensitiveFlagged(false);
      return;
    }
    let active = true;
    void analyzeSensitiveImage(url).then((flagged) => {
      if (active) setSensitiveFlagged(flagged);
    });
    return () => {
      active = false;
    };
  }, [url, props.attachment.spoiler, blurSensitive]);

  const effectiveSpoiler = Boolean(props.attachment.spoiler || (blurSensitive && sensitiveFlagged));
  const spoilerLabel = props.attachment.spoiler ? "Spoiler" : "Sensitive image";

  return (
    <ChatImageTile
      name={props.attachment.display_name}
      altText={props.attachment.alt_text}
      url={url}
      isGif={props.isGif}
      spoiler={effectiveSpoiler}
      spoilerLabel={spoilerLabel}
      loading={loading}
      error={error}
      compact={props.compact}
      onOpen={() => props.onOpen(url && blob ? { url, blob } : undefined)}
      onDownload={() =>
        void spacesAPI.downloadAttachment(
          props.spaceId,
          props.attachment.id,
          props.attachment.display_name,
        )
      }
      onRetry={retry}
      actions={props.actions}
    />
  );
}

function VideoAttachment(props: {
  spaceId: string;
  attachment: MessageAttachment;
  sizeLabel: string;
  onDownload(): void;
  actions?: ReactNode;
}) {
  const { url, loading, error, retry } = useAttachmentBlob(
    props.spaceId,
    props.attachment.id,
    true,
  );
  return (
    <ChatVideoCard
      name={props.attachment.display_name}
      sizeLabel={props.sizeLabel}
      url={url}
      spoiler={props.attachment.spoiler}
      loading={loading}
      error={error}
      onDownload={props.onDownload}
      onRetry={retry}
      actions={props.actions}
    />
  );
}

function AudioAttachment(props: {
  spaceId: string;
  attachment: MessageAttachment;
  sizeLabel: string;
  onDownload(): void;
  actions?: ReactNode;
}) {
  const { url, loading, error, retry } = useAttachmentBlob(
    props.spaceId,
    props.attachment.id,
    true,
  );
  if (
    props.attachment.duration_ms !== undefined ||
    (props.attachment.waveform && props.attachment.waveform.length > 0)
  ) {
    return (
      <VoiceMessagePlayer
        attachment={props.attachment}
        url={url}
        loading={loading}
        error={error}
        onDownload={props.onDownload}
        onRetry={retry}
        actions={props.actions}
      />
    );
  }
  return (
    <ChatAudioCard
      name={props.attachment.display_name}
      sizeLabel={props.sizeLabel}
      url={url}
      spoiler={props.attachment.spoiler}
      loading={loading}
      error={error}
      onDownload={props.onDownload}
      onRetry={retry}
      actions={props.actions}
    />
  );
}

function PdfAttachment(props: {
  spaceId: string;
  attachment: MessageAttachment;
  sizeLabel: string;
  onDownload(): void;
  actions?: ReactNode;
}) {
  const [requested, setRequested] = useState(false);
  const { url, loading, error } = useAttachmentBlob(props.spaceId, props.attachment.id, requested);
  return (
    <ChatPdfPreviewCard
      name={props.attachment.display_name}
      sizeLabel={props.sizeLabel}
      url={url}
      spoiler={props.attachment.spoiler}
      loading={loading}
      error={error}
      onRequestPreview={() => setRequested(true)}
      onDownload={props.onDownload}
      actions={props.actions}
    />
  );
}

function TextAttachment(props: {
  spaceId: string;
  attachment: MessageAttachment;
  sizeLabel: string;
  onDownload(): void;
  actions?: ReactNode;
}) {
  const canAutoLoad =
    !props.attachment.size_bytes || props.attachment.size_bytes <= MAX_TEXT_PREVIEW_BYTES;
  const { blob, loading } = useAttachmentBlob(props.spaceId, props.attachment.id, canAutoLoad);
  const [decoded, setDecoded] = useState<{ snippet: string; full: string; truncated: boolean }>();

  useEffect(() => {
    if (!blob) return;
    let active = true;
    const slice = blob.size > MAX_TEXT_PREVIEW_BYTES ? blob.slice(0, MAX_TEXT_PREVIEW_BYTES) : blob;
    void slice
      .text()
      .then((raw) => {
        if (!active) return;
        const lines = raw.replace(/\r\n?/g, "\n").split("\n");
        const truncated = lines.length > MAX_SNIPPET_LINES || blob.size > MAX_TEXT_PREVIEW_BYTES;
        const snippet = lines.slice(0, MAX_SNIPPET_LINES).join("\n");
        setDecoded({ snippet, full: raw, truncated });
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [blob]);

  return (
    <ChatTextPreviewCard
      name={props.attachment.display_name}
      sizeLabel={props.sizeLabel}
      extension={attachmentExtension(props.attachment.display_name)}
      icon={<FileNameIcon name={props.attachment.display_name} />}
      snippet={decoded?.snippet}
      fullText={decoded?.full}
      truncated={decoded?.truncated}
      spoiler={props.attachment.spoiler}
      loading={canAutoLoad && loading}
      onDownload={props.onDownload}
      actions={props.actions}
    />
  );
}

async function copyImageBlob(blob: Blob): Promise<void> {
  if (typeof ClipboardItem === "undefined" || !navigator.clipboard?.write) {
    throw new Error("Clipboard image copy is not supported.");
  }
  const pngBlob = blob.type === "image/png" ? blob : await convertImageToPng(blob);
  await navigator.clipboard.write([new ClipboardItem({ "image/png": pngBlob })]);
}

async function convertImageToPng(blob: Blob): Promise<Blob> {
  const bitmap = await createImageBitmap(blob);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas context unavailable.");
  ctx.drawImage(bitmap, 0, 0);
  bitmap.close();
  return new Promise<Blob>((resolve, reject) => {
    canvas.toBlob(
      (out) => (out ? resolve(out) : reject(new Error("PNG conversion failed."))),
      "image/png",
    );
  });
}
