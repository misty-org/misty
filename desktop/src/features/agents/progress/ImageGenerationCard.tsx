import { useCallback, useMemo, useState, type ReactNode } from "react";
import { Download, FolderOpen, Image as ImageIcon, Maximize2 } from "lucide-react";
import {
  Badge,
  CopyButton,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  IconButton,
  Pressable,
  Spinner,
  Surface,
  Text,
  glyphSlotClass,
  notify,
} from "@misty-ui/desktop";
import type { ProgressTool } from "@misty/agent-kit/progress/progressTimeline";
import { hasTauriInternals } from "@shared/platform/tauri";
import { revealInSystem } from "@shared/platform/openExternalLink";
import {
  downloadImage,
  parseImageGenerationStep,
  simplifyAspectRatio,
  type ResolvedImage,
} from "./imageGeneration";

export function ImageGenerationCard({
  step,
  live,
}: {
  readonly step: ProgressTool;
  readonly live: boolean;
}): ReactNode {
  const parsed = useMemo(() => parseImageGenerationStep(step, live), [step, live]);
  const [lightboxIndex, setLightboxIndex] = useState<number | undefined>();
  const [failedImages, setFailedImages] = useState<Record<string, true>>({});
  const [naturalSize, setNaturalSize] = useState<{
    src: string;
    width: number;
    height: number;
  } | null>(null);

  const primaryImage = parsed.images[0];
  const naturalInfo = useMemo(() => {
    if (
      !naturalSize ||
      naturalSize.src !== primaryImage?.src ||
      naturalSize.width <= 0 ||
      naturalSize.height <= 0
    ) {
      return null;
    }
    const simplified = simplifyAspectRatio(naturalSize.width, naturalSize.height);
    return {
      ratio: simplified.ratio,
      aspectRatioLabel: simplified.label,
      resolutionLabel: `${naturalSize.width} × ${naturalSize.height}`,
    };
  }, [naturalSize, primaryImage?.src]);

  const aspectRatio = naturalInfo?.ratio ?? parsed.aspectRatio;
  const aspectRatioLabel = parsed.aspectRatioLabel || naturalInfo?.aspectRatioLabel || "";
  const resolutionLabel = parsed.resolutionLabel || naturalInfo?.resolutionLabel || "";

  const lightboxImage = lightboxIndex === undefined ? undefined : parsed.images[lightboxIndex];
  const isBusy = parsed.status === "generating" || parsed.status === "partial";
  const canRevealLocal = Boolean(primaryImage?.localPath && hasTauriInternals());

  const handleDownload = useCallback(async (image: ResolvedImage) => {
    try {
      await downloadImage(image);
    } catch {
      notify({ tone: "error", message: "Couldn’t save the generated image." });
    }
  }, []);

  const handleReveal = useCallback(async (localPath: string) => {
    try {
      await revealInSystem(localPath);
    } catch {
      notify({ tone: "error", message: "Couldn’t reveal the image file." });
    }
  }, []);

  return (
    <section
      data-slot="image-generation-card"
      data-image-generation-id={step.id}
      aria-label="Image generation"
      className={parsed.images.length > 1 ? "w-full max-w-xl" : "w-full max-w-md"}
    >
      <Surface
        tone="card"
        edge="hairline"
        radius="xl"
        state={isBusy ? "working" : undefined}
        className="overflow-hidden"
      >
        <div className="flex min-w-0 items-center justify-between gap-2 border-b px-3 py-1.5">
          <div className="flex min-w-0 items-center gap-2">
            {isBusy ? (
              <Spinner size="sm" label="Generating image" />
            ) : (
              <Text bare tone="muted" className={glyphSlotClass}>
                <ImageIcon aria-hidden="true" />
              </Text>
            )}
            <Text size="meta" weight="medium" tone={isBusy ? "bright" : "default"}>
              {parsed.status === "generating"
                ? "Generating image"
                : parsed.status === "partial"
                  ? "Refining image"
                  : parsed.status === "failed"
                    ? "Image generation"
                    : parsed.status === "stopped"
                      ? "Image generation"
                      : "Generated image"}
            </Text>
            {parsed.status === "partial" ? <Badge tone="blue">Preview</Badge> : null}
            {parsed.status === "failed" ? <Badge tone="red">Failed</Badge> : null}
            {parsed.status === "stopped" ? <Badge tone="amber">Stopped</Badge> : null}
            {aspectRatioLabel ? <Badge variant="outline">{aspectRatioLabel}</Badge> : null}
            {parsed.transparentBackground ? <Badge variant="outline">Transparent</Badge> : null}
            {parsed.durationLabel ? (
              <Text size="caption" tone="muted" className="tabular-nums">
                {parsed.durationLabel}
              </Text>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-0.5">
            {parsed.prompt ? <CopyButton value={parsed.prompt} label="Copy prompt" /> : null}
            {primaryImage && parsed.status === "completed" ? (
              <>
                <IconButton
                  label="Download image"
                  onClick={() => void handleDownload(primaryImage)}
                >
                  <Download aria-hidden="true" />
                </IconButton>
                {canRevealLocal && primaryImage.localPath ? (
                  <IconButton
                    label="Show in folder"
                    onClick={() => void handleReveal(primaryImage.localPath!)}
                  >
                    <FolderOpen aria-hidden="true" />
                  </IconButton>
                ) : null}
                <IconButton label="View full size" onClick={() => setLightboxIndex(0)}>
                  <Maximize2 aria-hidden="true" />
                </IconButton>
              </>
            ) : null}
          </div>
        </div>

        {parsed.status === "generating" ? (
          <Surface
            tone="page"
            state="working"
            className="flex max-h-96 w-full flex-col items-center justify-center gap-2 p-6 text-center"
            style={{ aspectRatio: String(aspectRatio) }}
          >
            <Spinner size="lg" label={false} />
            <Text size="meta" tone="muted">
              Creating image
            </Text>
          </Surface>
        ) : parsed.status === "failed" || parsed.status === "stopped" ? (
          <div className="px-3 py-3">
            <Text size="meta" tone={parsed.status === "failed" ? "danger" : "muted"} wrap>
              {parsed.status === "stopped"
                ? "Image generation was stopped before completion."
                : parsed.failureReason}
            </Text>
          </div>
        ) : (
          <div
            className={
              parsed.images.length > 1 ? "grid grid-cols-2 gap-2 p-2" : "flex flex-col gap-2 p-2"
            }
          >
            {parsed.images.map((image, index) => {
              const broken = Boolean(failedImages[image.id]);
              return (
                <div
                  key={image.id}
                  className="relative w-full overflow-hidden rounded-lg"
                  style={{ aspectRatio: String(aspectRatio) }}
                >
                  {broken ? (
                    <Surface
                      tone="page"
                      radius="lg"
                      className="flex size-full flex-col items-center justify-center gap-1 p-4 text-center"
                    >
                      <Text size="meta" tone="muted" wrap>
                        Couldn’t display this image.
                      </Text>
                    </Surface>
                  ) : (
                    <Pressable
                      aria-label={`View ${image.filename} full size`}
                      className="block size-full overflow-hidden rounded-lg"
                      onClick={() => setLightboxIndex(index)}
                    >
                      <Surface
                        tone="page"
                        radius="lg"
                        className="flex size-full items-center justify-center overflow-hidden"
                      >
                        <img
                          src={image.src}
                          alt={parsed.prompt || "Generated image"}
                          className="block max-h-96 size-full object-contain"
                          draggable={false}
                          onLoad={(event) => {
                            if (index === 0) {
                              setNaturalSize({
                                src: image.src,
                                width: event.currentTarget.naturalWidth,
                                height: event.currentTarget.naturalHeight,
                              });
                            }
                          }}
                          onError={() => setFailedImages((prev) => ({ ...prev, [image.id]: true }))}
                        />
                      </Surface>
                    </Pressable>
                  )}
                  {parsed.status === "partial" ? (
                    <Surface
                      tone="card"
                      edge="hairline"
                      radius="md"
                      raised
                      className="pointer-events-none absolute bottom-2 left-2 flex items-center gap-1.5 px-2 py-1"
                    >
                      <Spinner size="sm" label={false} />
                      <Text size="caption" tone="muted">
                        Refining preview
                      </Text>
                    </Surface>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}

        {parsed.prompt ? (
          <div className="border-t px-3 py-2">
            <Text size="meta" tone="muted" lines={2} full>
              {parsed.prompt}
            </Text>
          </div>
        ) : null}
      </Surface>

      <Dialog
        open={lightboxImage !== undefined}
        onOpenChange={(open) => {
          if (!open) setLightboxIndex(undefined);
        }}
      >
        <DialogContent size="media">
          <DialogHeader>
            <div className="flex min-w-0 flex-1 items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2">
                <DialogTitle>
                  <Text bare size="control" weight="semibold" tone="bright">
                    {lightboxImage?.filename ?? "Generated image"}
                  </Text>
                </DialogTitle>
                {aspectRatioLabel ? <Badge variant="outline">{aspectRatioLabel}</Badge> : null}
                {resolutionLabel ? (
                  <Text size="caption" tone="muted" className="tabular-nums">
                    {resolutionLabel}
                  </Text>
                ) : null}
              </div>
              {lightboxImage ? (
                <div className="flex shrink-0 items-center gap-1">
                  {parsed.prompt ? <CopyButton value={parsed.prompt} label="Copy prompt" /> : null}
                  <IconButton
                    label="Download image"
                    onClick={() => void handleDownload(lightboxImage)}
                  >
                    <Download aria-hidden="true" />
                  </IconButton>
                  {lightboxImage.localPath && hasTauriInternals() ? (
                    <IconButton
                      label="Show in folder"
                      onClick={() => void handleReveal(lightboxImage.localPath!)}
                    >
                      <FolderOpen aria-hidden="true" />
                    </IconButton>
                  ) : null}
                </div>
              ) : null}
            </div>
          </DialogHeader>
          <DialogBody className="flex items-center justify-center p-4">
            {lightboxImage ? (
              <img
                src={lightboxImage.src}
                alt={parsed.prompt || lightboxImage.filename}
                className="block max-h-full max-w-full object-contain"
                draggable={false}
              />
            ) : null}
          </DialogBody>
          {parsed.prompt ? (
            <div className="shrink-0 border-t px-4 py-3">
              <Text size="meta" tone="muted" wrap>
                {parsed.prompt}
              </Text>
            </div>
          ) : null}
        </DialogContent>
      </Dialog>
    </section>
  );
}
