import { useCallback, useEffect, useRef, useState, type PointerEvent } from "react";
import { ArrowUpRight, Pencil, Square, Trash2, Type, Undo2 } from "lucide-react";
import {
  Button,
  ColorSwatch,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  notify,
  Surface,
  Text,
} from "@misty-ui/desktop";
import {
  drawAnnotationShape,
  resolveAnnotationPalette,
  TONE_CHOICES,
  type AnnotationShape,
  type DrawTool,
  type Point,
  type ToneChoice,
} from "./pageAnnotateCanvas";
import {
  closePageAnnotation,
  usePageAnnotate,
  type AnnotatingSnapshot,
} from "./pageAnnotateStore";
import { formatAnnotatedSnapshotText, sendToActiveComposer } from "./sendToChat";

interface PendingText {
  at: Point;
  percentX: number;
  percentY: number;
  value: string;
}

function AnnotateSession({ snapshot }: { snapshot: AnnotatingSnapshot }) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const [tool, setTool] = useState<DrawTool>("pen");
  const [tone, setTone] = useState<ToneChoice>(TONE_CHOICES[0]!);
  const [shapes, setShapes] = useState<AnnotationShape[]>([]);
  const [draftShape, setDraftShape] = useState<AnnotationShape | null>(null);
  const [pendingText, setPendingText] = useState<PendingText | null>(null);
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const [imageSize, setImageSize] = useState<{ width: number; height: number } | null>(null);

  const renderCanvas = useCallback(
    (list: readonly AnnotationShape[], live: AnnotationShape | null) => {
      const canvas = canvasRef.current;
      const img = imageRef.current;
      if (!canvas || !img || !img.naturalWidth || !img.naturalHeight) return;
      if (canvas.width !== img.naturalWidth || canvas.height !== img.naturalHeight) {
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
      }
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
      const scaleFactor = Math.max(0.8, canvas.width / 1000);
      const palette = resolveAnnotationPalette();
      for (const shape of list) drawAnnotationShape(ctx, shape, scaleFactor, palette);
      if (live) drawAnnotationShape(ctx, live, scaleFactor, palette);
    },
    [],
  );

  useEffect(() => {
    const img = new Image();
    img.onload = () => {
      imageRef.current = img;
      setImageSize({ width: img.naturalWidth, height: img.naturalHeight });
    };
    img.src = snapshot.dataUrl;
    return () => {
      imageRef.current = null;
    };
  }, [snapshot.dataUrl]);

  useEffect(() => {
    if (imageSize) renderCanvas(shapes, draftShape);
  }, [imageSize, shapes, draftShape, renderCanvas]);

  const undo = useCallback(() => {
    setShapes((prev) => prev.slice(0, -1));
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "z" && !event.shiftKey) {
        if (document.activeElement instanceof HTMLInputElement) return;
        event.preventDefault();
        undo();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [undo]);

  const canvasPoint = (event: PointerEvent<HTMLCanvasElement>): Point | null => {
    const canvas = canvasRef.current;
    if (!canvas) return null;
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return null;
    return {
      x: ((event.clientX - rect.left) / rect.width) * canvas.width,
      y: ((event.clientY - rect.top) / rect.height) * canvas.height,
    };
  };

  const commitPendingText = () => {
    if (!pendingText) return;
    const label = pendingText.value.trim();
    if (label) {
      setShapes((prev) => [
        ...prev,
        { kind: "text", colorVar: tone.cssVar, at: pendingText.at, text: label },
      ]);
    }
    setPendingText(null);
  };

  const handlePointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0) return;
    const point = canvasPoint(event);
    if (!point) return;
    if (tool === "text") {
      if (pendingText) commitPendingText();
      const canvas = canvasRef.current;
      const rect = canvas?.getBoundingClientRect();
      const percentX = rect && rect.width ? ((event.clientX - rect.left) / rect.width) * 100 : 50;
      const percentY = rect && rect.height ? ((event.clientY - rect.top) / rect.height) * 100 : 50;
      setPendingText({ at: point, percentX, percentY, value: "" });
      return;
    }
    if (pendingText) commitPendingText();
    event.currentTarget.setPointerCapture(event.pointerId);
    if (tool === "pen") {
      setDraftShape({ kind: "pen", colorVar: tone.cssVar, points: [point] });
    } else if (tool === "box") {
      setDraftShape({ kind: "box", colorVar: tone.cssVar, start: point, end: point });
    } else {
      setDraftShape({ kind: "arrow", colorVar: tone.cssVar, start: point, end: point });
    }
  };

  const handlePointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    if (!draftShape) return;
    const point = canvasPoint(event);
    if (!point) return;
    setDraftShape((prev) => {
      if (!prev) return null;
      if (prev.kind === "pen") {
        const last = prev.points.at(-1);
        if (last && Math.hypot(point.x - last.x, point.y - last.y) < 2) return prev;
        return { ...prev, points: [...prev.points, point] };
      }
      if (prev.kind === "box" || prev.kind === "arrow") {
        return { ...prev, end: point };
      }
      return prev;
    });
  };

  const finishDraft = () => {
    if (!draftShape) return;
    setShapes((prev) => [...prev, draftShape]);
    setDraftShape(null);
  };

  const handleSend = async () => {
    if (sending) return;
    const finalShapes =
      pendingText && pendingText.value.trim()
        ? [
            ...shapes,
            {
              kind: "text" as const,
              colorVar: tone.cssVar,
              at: pendingText.at,
              text: pendingText.value.trim(),
            },
          ]
        : shapes;
    setPendingText(null);
    setShapes(finalShapes);
    renderCanvas(finalShapes, null);

    const canvas = canvasRef.current;
    if (!canvas) return;
    setSending(true);
    try {
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((next) => resolve(next), "image/png"),
      );
      if (!blob) throw new Error("Couldn't export the annotated image.");
      const file = new File([blob], "annotated-page.png", { type: "image/png" });
      const text = formatAnnotatedSnapshotText(snapshot.url, note);
      closePageAnnotation();
      const outcome = await sendToActiveComposer({
        text,
        files: [file],
        anchor: document.querySelector<HTMLElement>("[data-browser-shortcuts]"),
      });
      if (outcome === "sent") {
        notify({ message: "Added annotated snapshot to chat." });
      } else if (outcome === "clipboard") {
        notify({ message: "Copied snapshot note. Open a chat to attach the screenshot." });
      } else {
        notify({ message: "Open a chat composer to send the annotated snapshot.", tone: "error" });
      }
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Couldn't send the annotated snapshot.",
        tone: "error",
      });
    } finally {
      setSending(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && closePageAnnotation()}>
      <DialogContent size="media" layout="scroll">
        <DialogHeader>
          <DialogTitle>Annotate page</DialogTitle>
          <div className="ml-4 flex min-w-0 items-center gap-1">
            <IconButton
              label="Freehand pen"
              aria-pressed={tool === "pen"}
              onClick={() => setTool("pen")}
            >
              <Pencil />
            </IconButton>
            <IconButton
              label="Highlight box"
              aria-pressed={tool === "box"}
              onClick={() => setTool("box")}
            >
              <Square />
            </IconButton>
            <IconButton
              label="Arrow"
              aria-pressed={tool === "arrow"}
              onClick={() => setTool("arrow")}
            >
              <ArrowUpRight />
            </IconButton>
            <IconButton
              label="Text note"
              aria-pressed={tool === "text"}
              onClick={() => setTool("text")}
            >
              <Type />
            </IconButton>
          </div>
          <div
            role="radiogroup"
            aria-label="Annotation color"
            className="ml-3 flex items-center gap-1.5"
          >
            {TONE_CHOICES.map((choice) => (
              <ColorSwatch
                key={choice.id}
                radio
                label={choice.label}
                color={`var(${choice.cssVar})`}
                selected={tone.id === choice.id}
                onClick={() => setTone(choice)}
              />
            ))}
          </div>
          <div className="ml-auto flex items-center gap-1">
            <IconButton label="Undo" disabled={!shapes.length} onClick={undo}>
              <Undo2 />
            </IconButton>
            <IconButton
              label="Clear annotations"
              disabled={!shapes.length && !pendingText}
              onClick={() => {
                setShapes([]);
                setDraftShape(null);
                setPendingText(null);
              }}
            >
              <Trash2 />
            </IconButton>
          </div>
        </DialogHeader>

        <DialogBody className="flex items-center justify-center p-4">
          <div className="relative inline-flex max-h-full max-w-full items-center justify-center">
            <canvas
              ref={canvasRef}
              onPointerDown={handlePointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={finishDraft}
              onPointerCancel={finishDraft}
              className="max-h-full max-w-full cursor-crosshair rounded-lg border touch-none"
            />
            {pendingText ? (
              <Surface
                tone="card"
                className="absolute flex items-center gap-1.5 rounded-lg border p-1.5"
                style={{
                  left: `${Math.min(Math.max(pendingText.percentX, 4), 72)}%`,
                  top: `${Math.min(Math.max(pendingText.percentY, 4), 86)}%`,
                }}
              >
                <Input
                  variant="compact"
                  autoFocus
                  aria-label="Annotation text"
                  placeholder="Label…"
                  value={pendingText.value}
                  className="w-40"
                  onChange={(event) =>
                    setPendingText((current) =>
                      current ? { ...current, value: event.target.value } : null,
                    )
                  }
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      commitPendingText();
                    } else if (event.key === "Escape") {
                      event.preventDefault();
                      event.stopPropagation();
                      setPendingText(null);
                    }
                  }}
                />
                <Button size="sm" variant="primary" onClick={commitPendingText}>
                  Add
                </Button>
              </Surface>
            ) : null}
          </div>
        </DialogBody>

        <DialogFooter
          start={
            <div className="flex min-w-0 items-center gap-2">
              <Input
                wide
                aria-label="Note for chat"
                placeholder="Describe what should change…"
                value={note}
                onChange={(event) => setNote(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                    event.preventDefault();
                    void handleSend();
                  }
                }}
              />
              {shapes.length > 0 ? (
                <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                  {shapes.length === 1 ? "1 mark" : `${shapes.length} marks`}
                </Text>
              ) : null}
            </div>
          }
        >
          <Button variant="secondary" onClick={closePageAnnotation}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={sending || !imageSize}
            onClick={() => void handleSend()}
          >
            Send to chat
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Opens the live page annotation editor when a snapshot capture is active for this tab. */
export function PageAnnotateDialog({ tabId }: { tabId: string }) {
  const annotating = usePageAnnotate((state) => state.annotating);
  if (!annotating || annotating.tabId !== tabId) return null;
  return <AnnotateSession key={annotating.dataUrl} snapshot={annotating} />;
}
