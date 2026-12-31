import { useEffect, useMemo, useRef, type MouseEvent } from "react";
import { MapPin } from "lucide-react";
import { Button, Pressable, Surface, Text, Tooltip, cn } from "@misty-ui/desktop";
import {
  describeAnchor,
  type ArtifactCommentAnchor,
  type ArtifactCommentThread,
} from "./artifactCommentsApi";

export interface CanvasCommentOverlayProps {
  mode: "canvas" | "html";
  threads: readonly ArtifactCommentThread[];
  pinMode: boolean;
  onPinModeChange(active: boolean): void;
  selectedThreadId?: string | null;
  onSelectThread(thread: ArtifactCommentThread): void;
  onCreatePin(anchor: ArtifactCommentAnchor): void;
  /** Optional pending pin preview before the user submits the new comment. */
  pendingAnchor?: ArtifactCommentAnchor | null;
  /** Optional callback to inspect the canvas element under a click. */
  resolveElementAt?(
    clientX: number,
    clientY: number,
  ): { elementId?: string; label?: string } | null;
  /** Whether resolved pins should also appear on the overlay. */
  showResolved?: boolean;
}

interface PositionedPin {
  thread: ArtifactCommentThread;
  number: number;
  x: number;
  y: number;
}

function clampPercent(value: number): number {
  return Math.round(Math.min(98, Math.max(2, value)) * 10) / 10;
}

export function CanvasCommentOverlay({
  mode,
  threads,
  pinMode,
  onPinModeChange,
  selectedThreadId,
  onSelectThread,
  onCreatePin,
  pendingAnchor,
  resolveElementAt,
  showResolved = false,
}: CanvasCommentOverlayProps) {
  const layerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!pinMode) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onPinModeChange(false);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onPinModeChange, pinMode]);

  const pins = useMemo<PositionedPin[]>(() => {
    const out: PositionedPin[] = [];
    let index = 1;
    for (const thread of threads) {
      const anchor = thread.anchor;
      if (
        (anchor.kind === "canvas" || anchor.kind === "html") &&
        typeof anchor.x === "number" &&
        typeof anchor.y === "number"
      ) {
        const number = index;
        index += 1;
        if (thread.status === "open" || showResolved || thread.id === selectedThreadId) {
          out.push({ thread, number, x: anchor.x, y: anchor.y });
        }
      }
    }
    return out;
  }, [selectedThreadId, showResolved, threads]);

  const handleSurfaceClick = (event: MouseEvent<HTMLDivElement>) => {
    if (!pinMode || !layerRef.current) return;
    const rect = layerRef.current.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const x = clampPercent(((event.clientX - rect.left) / rect.width) * 100);
    const y = clampPercent(((event.clientY - rect.top) / rect.height) * 100);

    if (mode === "canvas") {
      const element = resolveElementAt?.(event.clientX, event.clientY) ?? null;
      onCreatePin({
        kind: "canvas",
        x,
        y,
        ...(element?.elementId ? { elementId: element.elementId } : {}),
        ...(element?.label ? { label: element.label } : {}),
      });
    } else {
      onCreatePin({
        kind: "html",
        x,
        y,
      });
    }
  };

  const pendingCoords =
    pendingAnchor &&
    (pendingAnchor.kind === "canvas" || pendingAnchor.kind === "html") &&
    typeof pendingAnchor.x === "number" &&
    typeof pendingAnchor.y === "number"
      ? { x: pendingAnchor.x, y: pendingAnchor.y }
      : null;

  return (
    <div
      ref={layerRef}
      data-comment-overlay={mode}
      className={
        pinMode
          ? "pointer-events-auto absolute inset-0 z-30 cursor-crosshair"
          : "pointer-events-none absolute inset-0 z-30"
      }
      onClick={handleSurfaceClick}
    >
      {pinMode ? (
        <div
          className="pointer-events-auto absolute inset-x-0 top-2 z-40 mx-auto w-fit"
          onClick={(event) => event.stopPropagation()}
        >
          <Surface
            tone="card"
            edge="hairline"
            radius="full"
            raised
            className="flex items-center gap-2 px-3 py-1"
          >
            <MapPin className="size-(--ui-icon-compact) shrink-0 text-tone-blue" />
            <Text size="caption" tone="default">
              {mode === "html"
                ? "Click anywhere on the preview to pin a comment"
                : "Click anywhere on the canvas to pin a comment"}
            </Text>
            <Button size="sm" variant="quiet" onClick={() => onPinModeChange(false)}>
              Done
            </Button>
          </Surface>
        </div>
      ) : null}

      {pins.map((pin) => {
        const active = pin.thread.id === selectedThreadId;
        const resolved = pin.thread.status === "resolved";
        const preview = pin.thread.body.slice(0, 80);
        const anchorText = describeAnchor(pin.thread.anchor);
        const tip = `${pin.thread.author_name || "Comment"}: ${preview}${pin.thread.body.length > 80 ? "…" : ""}${anchorText ? ` (${anchorText})` : ""}`;
        return (
          <div
            key={pin.thread.id}
            className="pointer-events-auto absolute -m-3"
            style={{ left: `${pin.x}%`, top: `${pin.y}%` }}
            onClick={(event) => event.stopPropagation()}
          >
            <Tooltip content={tip}>
              <Pressable
                type="button"
                aria-label={`Open comment pin ${pin.number}`}
                aria-pressed={active}
                onClick={() => onSelectThread(pin.thread)}
                className={cn(
                  "block size-6 rounded-full transition-transform",
                  resolved ? undefined : active ? "scale-110" : "hover:scale-105",
                )}
              >
                <Surface
                  as="span"
                  tone={resolved || active ? "none" : "card"}
                  edge={resolved || active ? "none" : "strong"}
                  radius="full"
                  className={cn(
                    "flex size-full items-center justify-center",
                    resolved
                      ? "border border-tone-green bg-tone-green/20 text-tone-green"
                      : active
                        ? "border border-tone-blue bg-tone-blue"
                        : "hover:border-tone-blue",
                  )}
                >
                  <Text bare size="micro" weight="semibold" tone={resolved ? undefined : "bright"}>
                    {pin.number}
                  </Text>
                </Surface>
              </Pressable>
            </Tooltip>
          </div>
        );
      })}

      {pendingCoords ? (
        <div
          className="pointer-events-none absolute -m-3"
          style={{ left: `${pendingCoords.x}%`, top: `${pendingCoords.y}%` }}
        >
          <span className="flex size-6 items-center justify-center rounded-full border border-tone-blue bg-tone-blue/25 text-micro font-semibold text-tone-blue">
            +
          </span>
        </div>
      ) : null}
    </div>
  );
}
