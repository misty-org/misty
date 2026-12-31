import type { PreviewErrorComponent, PreviewResource } from "./previewTypes";
import { errorText } from "@/shared/lib/format";
import { FileQuestion } from "lucide-react";
import { useEffect, useState } from "react";
import { friendlyType, sourceExtension } from "./previewFormat";
import {
  audioMimeTypes,
  imageMimeTypes,
  officeExtensions,
  textExtensions,
  videoMimeTypes,
} from "./previewMediaTables";
import { PreviewAudio } from "./PreviewAudio";
import { PreviewCode } from "./PreviewCode";
import { PreviewMarkdown } from "./PreviewMarkdown";
import { PreviewMessage } from "./PreviewPrimitives";
import { OfficeDocumentPreview } from "./OfficeDocumentPreview";
import {
  cn,
  MenuItem,
  PaneLoading,
  PlaceholderIcon,
  Surface,
  Text,
  ZoomControl,
  lazyTool,
  ToolSuspense,
} from "@misty-ui/desktop";

const PdfViewer = lazyTool(() => import("./PdfViewerView"));

export interface PreviewText {
  text: string;
  truncated: boolean;
}

function StartOnly({ shown }: { shown: boolean }) {
  if (!shown) return null;
  return (
    <Text size="meta" tone="muted" wrap className="pt-4">
      Showing the start of this file
    </Text>
  );
}

export function EmbeddedUniversalPreviewView(props: {
  runtime: EmbeddedPreviewRuntime;
  name: string;
  mimeType: string;
  url: string;
  placeholder?: string;
  loading?: boolean;
  error?: string;
  imageRef?: React.RefObject<HTMLImageElement | null>;
  videoRef?: React.RefObject<HTMLVideoElement | null>;
  mediaStyle?: React.CSSProperties;
  autoPlay?: boolean;
  loop?: boolean;
  startAt?: number;
  onVideoEnded?: () => void;
  onVideoMetadata?: () => void;
  onVideoTime?: () => void;
  fallbackAction?: React.ReactNode;
  text?: PreviewText;
  compact?: boolean;
}) {
  const extension = sourceExtension({ path: "", name: props.name });
  const isImage = props.mimeType.startsWith("image/") || Boolean(imageMimeTypes[extension]);
  const isVideo = props.mimeType.startsWith("video/") || Boolean(videoMimeTypes[extension]);
  const isAudio = props.mimeType.startsWith("audio/") || Boolean(audioMimeTypes[extension]);
  const isPdf = props.mimeType === "application/pdf" || extension === "pdf";
  const isRichOffice = extension === "docx" || extension === "pptx";
  const isReadableDocument =
    !isRichOffice &&
    (textExtensions.has(extension) || officeExtensions.has(extension) || extension === "zip");
  const {
    resource,
    loading: documentLoading,
    error: documentError,
  } = useEmbeddedDocument(
    props.url,
    extension,
    props.mimeType,
    isReadableDocument && !props.text,
    props.runtime.readBytes,
    props.runtime.extractDocumentText,
  );
  if (props.loading || documentLoading) return <PaneLoading label="Loading preview" />;
  if (props.error || documentError)
    return (
      <>
        <props.runtime.Error
          error={props.error || documentError}
          scope="files:embedded-preview"
          title="File preview could not be loaded"
        />
        <PreviewMessage
          icon={<PlaceholderIcon icon={FileQuestion} />}
          title="Preview needs attention"
          detail="This file couldn't be previewed."
          action={props.fallbackAction}
        />
      </>
    );
  if (isImage && props.placeholder)
    return (
      <PreviewImage
        key={`${props.url}:${props.placeholder}`}
        name={props.name}
        url={props.url}
        placeholder={props.placeholder}
        imageRef={props.imageRef}
        mediaStyle={props.mediaStyle}
      />
    );
  if (isImage && props.url)
    return (
      <ZoomableImage
        name={props.name}
        url={props.url}
        imageRef={props.imageRef}
        mediaStyle={props.mediaStyle}
        compact={props.compact}
      />
    );
  if (isVideo && props.url)
    return (
      <PreviewVideo
        key={props.url}
        url={props.url}
        placeholder={props.placeholder}
        videoRef={props.videoRef}
        mediaStyle={props.mediaStyle}
        autoPlay={props.autoPlay}
        loop={props.loop}
        startAt={props.startAt}
        onEnded={props.onVideoEnded}
        onMetadata={props.onVideoMetadata}
        onTime={props.onVideoTime}
      />
    );
  if (isAudio && props.url)
    return (
      <PreviewAudio key={props.url} url={props.url} name={props.name} startAt={props.startAt} />
    );
  if (isRichOffice && props.url)
    return (
      <OfficeDocumentPreview
        extension={extension}
        name={props.name}
        url={props.url}
        readBytes={async (targetUrl) =>
          new Uint8Array(await props.runtime.readBytes(targetUrl, new AbortController().signal))
        }
        compact={props.compact}
      />
    );
  if (isPdf && props.url)
    return (
      <ToolSuspense
        label="Loading the PDF viewer"
        what="the PDF viewer"
        frame={(state) => (
          <Surface tone="card" className="h-full w-full">
            {state}
          </Surface>
        )}
      >
        <PdfViewer
          Error={props.runtime.Error}
          url={props.url}
          name={props.name}
          compact={props.compact}
        />
      </ToolSuspense>
    );
  const markdown = extension === "md" || extension === "markdown";
  const given = props.text;
  const shown = given
    ? { kind: markdown ? "markdown" : "text", text: given.text, truncated: given.truncated }
    : resource?.kind === "markdown" || resource?.kind === "text"
      ? { kind: resource.kind, text: resource.text ?? "", truncated: false }
      : null;
  if (shown?.kind === "markdown")
    return (
      <article
        className={cn(
          "mx-auto h-full w-full max-w-4xl overflow-auto",
          props.compact ? "p-3" : "px-8 py-10",
        )}
      >
        <PreviewMarkdown text={shown.text} />
        <StartOnly shown={shown.truncated} />
      </article>
    );
  if (shown?.kind === "text")
    return (
      <div className={cn("h-full w-full overflow-auto", props.compact ? "p-3" : "p-7")}>
        <PreviewCode code={shown.text} extension={extension} whole={!shown.truncated} />
        <StartOnly shown={shown.truncated} />
      </div>
    );
  if (resource?.kind === "document")
    return (
      <article
        className={cn(
          "mx-auto h-full w-full max-w-4xl overflow-auto text-left",
          props.compact ? "p-3" : "px-10 py-12",
        )}
      >
        <Text size="body" tone="muted" wrap className="whitespace-pre-wrap">
          {resource.text || "This document contains no readable text."}
        </Text>
      </article>
    );
  return (
    <PreviewMessage
      icon={<PlaceholderIcon icon={FileQuestion} />}
      title={`${friendlyType(extension, props.mimeType)} file`}
      detail="Misty can inspect this file and make the original available to you."
      action={props.fallbackAction}
    />
  );
}

function PreviewVideo(props: {
  url: string;
  placeholder?: string;
  videoRef?: React.RefObject<HTMLVideoElement | null>;
  mediaStyle?: React.CSSProperties;
  autoPlay?: boolean;
  loop?: boolean;
  startAt?: number;
  onEnded?: () => void;
  onMetadata?: () => void;
  onTime?: () => void;
}) {
  const [ready, setReady] = useState(false);
  const [placeholderShown, setPlaceholderShown] = useState(Boolean(props.placeholder));
  return (
    <div className="grid h-full w-full place-items-center">
      {!ready && placeholderShown ? (
        <img
          aria-hidden="true"
          alt=""
          src={props.placeholder}
          className="col-start-1 row-start-1 block h-full w-full object-contain"
          onError={() => setPlaceholderShown(false)}
        />
      ) : null}
      <video
        ref={props.videoRef}
        className={cn(
          "col-start-1 row-start-1 block max-h-full max-w-full object-contain transition-[filter,transform]",
          !ready && "invisible",
        )}
        style={props.mediaStyle}
        src={props.url}
        poster={props.placeholder}
        controls
        preload="metadata"
        autoPlay={props.autoPlay}
        loop={props.loop}
        onEnded={props.onEnded}
        onLoadedMetadata={(event) => {
          if (props.startAt) event.currentTarget.currentTime = props.startAt;
          setReady(true);
          props.onMetadata?.();
        }}
        onError={() => setReady(true)}
        onTimeUpdate={props.onTime}
      />
    </div>
  );
}

function PreviewImage(props: {
  name: string;
  url: string;
  placeholder: string;
  imageRef?: React.RefObject<HTMLImageElement | null>;
  mediaStyle?: React.CSSProperties;
}) {
  const [ready, setReady] = useState(false);
  const [placeholderShown, setPlaceholderShown] = useState(true);
  return (
    <div className="grid h-full w-full place-items-center">
      {!ready && placeholderShown ? (
        <img
          aria-hidden="true"
          alt=""
          src={props.placeholder}
          className="col-start-1 row-start-1 block h-full w-full object-contain"
          onError={() => setPlaceholderShown(false)}
        />
      ) : null}
      {props.url ? (
        <img
          ref={props.imageRef}
          className={cn(
            "col-start-1 row-start-1 block max-h-full max-w-full object-contain transition-[filter,transform]",
            !ready && "invisible",
          )}
          style={props.mediaStyle}
          src={props.url}
          alt={props.name}
          decoding="async"
          onLoad={(event) => {
            void event.currentTarget
              .decode()
              .catch(() => undefined)
              .finally(() => setReady(true));
          }}
          onError={() => setReady(true)}
        />
      ) : null}
    </div>
  );
}

function useEmbeddedDocument(
  url: string,
  extension: string,
  mimeType: string,
  enabled: boolean,
  readBytes: EmbeddedPreviewRuntime["readBytes"],
  extractDocumentText: EmbeddedPreviewRuntime["extractDocumentText"],
) {
  const [resource, setResource] = useState<PreviewResource | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    const lifetime = new AbortController();
    setResource(null);
    setError("");
    if (!enabled || !url) {
      setLoading(false);
      return () => undefined;
    }
    setLoading(true);
    void readBytes(url, lifetime.signal)
      .then(async (buffer) => {
        const bytes = new Uint8Array(buffer);
        if (officeExtensions.has(extension) || extension === "zip") {
          if (!extractDocumentText) throw new Error("The document reader is unavailable.");
          return {
            kind: "document" as const,
            text: await extractDocumentText(extension, bytes),
            mimeType,
          };
        }
        const text = new TextDecoder().decode(bytes);
        return {
          kind:
            extension === "md" || extension === "markdown"
              ? ("markdown" as const)
              : ("text" as const),
          text,
          mimeType,
        };
      })
      .then((next) => {
        if (active) setResource(next);
      })
      .catch((reason) => {
        if (active) setError(errorText(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
      lifetime.abort();
    };
  }, [enabled, extension, mimeType, url, readBytes, extractDocumentText]);
  return { resource, loading, error };
}

interface EmbeddedPreviewRuntime {
  extractDocumentText?: (extension: string, bytes: Uint8Array) => Promise<string>;
  Error: PreviewErrorComponent;
  readBytes(url: string, signal: AbortSignal): Promise<ArrayBuffer>;
}

const IMAGE_ZOOM_LEVELS = [0.5, 1, 1.5, 2, 3, 4];

function ZoomableImage({
  name,
  url,
  imageRef,
  mediaStyle,
  compact,
}: {
  name: string;
  url: string;
  imageRef?: React.RefObject<HTMLImageElement | null>;
  mediaStyle?: React.CSSProperties;
  compact?: boolean;
}) {
  const [zoom, setZoom] = useState(1);
  if (compact) {
    return (
      <img
        ref={imageRef}
        className="block max-h-full max-w-full object-contain transition-[filter,transform]"
        style={mediaStyle}
        src={url}
        alt={name}
      />
    );
  }
  return (
    <div className="relative flex h-full w-full flex-col">
      <div className="flex flex-none items-center justify-between gap-2 border-b border-[var(--workbench-divider)] px-3 py-1">
        <Text size="caption" tone="muted">
          {name}
        </Text>
        <ZoomControl
          value={`${Math.round(zoom * 100)}%`}
          canZoomOut={zoom > 0.25}
          canZoomIn={zoom < 4}
          onZoomOut={() => setZoom((z) => Math.max(0.25, Math.round((z - 0.25) * 100) / 100))}
          onZoomIn={() => setZoom((z) => Math.min(4, Math.round((z + 0.25) * 100) / 100))}
        >
          {IMAGE_ZOOM_LEVELS.map((level) => (
            <MenuItem
              key={level}
              label={`${Math.round(level * 100)}%`}
              onSelect={() => setZoom(level)}
            />
          ))}
        </ZoomControl>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-4">
        <img
          ref={imageRef}
          className="block max-h-full max-w-full object-contain transition-[filter,transform]"
          style={{
            ...mediaStyle,
            transform: `${mediaStyle?.transform ? `${mediaStyle.transform} ` : ""}scale(${zoom})`,
          }}
          src={url}
          alt={name}
        />
      </div>
    </div>
  );
}
