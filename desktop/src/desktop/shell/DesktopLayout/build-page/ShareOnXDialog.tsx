import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { Copy, Download, ExternalLink, Shield } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { openExternalLink } from "@/shared/platform/openExternalLink";

interface SharePayload {
  title: string;
  excerpt: string;
  engineLabel?: string;
}

const useShareOnXStore = create<{
  open: boolean;
  payload: SharePayload | null;
  openDialog(payload: SharePayload): void;
  close(): void;
}>((set) => ({
  open: false,
  payload: null,
  openDialog: (payload) => set({ open: true, payload }),
  close: () => set({ open: false }),
}));

export function openShareOnXDialog(payload: SharePayload) {
  useShareOnXStore.getState().openDialog(payload);
}

function redactSensitive(text: string): string {
  return text
    .replace(/\b(?:sk|pk|ghp|gho|glpat|xoxb|xoxp|mrp|AIza)[A-Za-z0-9_-]{12,}\b/g, "[REDACTED_KEY]")
    .replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "[redacted@email]")
    .replace(/(?:\/Users\/|\/home\/|C:\\Users\\)[^/\s\\]+/g, "~/…");
}

function drawCard(canvas: HTMLCanvasElement, title: string, excerpt: string, engineLabel: string) {
  const width = 1200;
  const height = 675;
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const isLight =
    typeof document !== "undefined" && document.documentElement.dataset.theme === "light";

  const grad = ctx.createLinearGradient(0, 0, width, height);
  if (isLight) {
    grad.addColorStop(0, "#eef2ff");
    grad.addColorStop(1, "#f8fafc");
  } else {
    grad.addColorStop(0, "#11131a");
    grad.addColorStop(1, "#1e1b2e");
  }
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, width, height);

  // Inner card surface
  const pad = 56;
  ctx.fillStyle = isLight ? "#ffffff" : "#18181f";
  ctx.strokeStyle = isLight ? "#d4d4d8" : "#2e2e3a";
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.roundRect(pad, pad, width - pad * 2, height - pad * 2, 24);
  ctx.fill();
  ctx.stroke();

  // Header brand + engine pill
  ctx.fillStyle = isLight ? "#18181b" : "#f4f4f5";
  ctx.font = "700 28px system-ui, -apple-system, sans-serif";
  ctx.fillText("Misty", pad + 40, pad + 64);

  if (engineLabel) {
    ctx.fillStyle = isLight ? "#52525b" : "#a1a1aa";
    ctx.font = "500 22px system-ui, -apple-system, sans-serif";
    ctx.fillText(`Built with ${engineLabel}`, pad + 136, pad + 63);
  }

  // Title
  ctx.fillStyle = isLight ? "#09090b" : "#ffffff";
  ctx.font = "700 38px system-ui, -apple-system, sans-serif";
  ctx.fillText(title.slice(0, 56), pad + 40, pad + 140);

  // Body lines wrapped
  ctx.fillStyle = isLight ? "#3f3f46" : "#d4d4d8";
  ctx.font = "400 26px system-ui, -apple-system, sans-serif";
  const words = excerpt.replace(/\s+/g, " ").trim().split(" ");
  let line = "";
  let y = pad + 206;
  const maxWidth = width - pad * 2 - 80;
  let lineCount = 0;
  for (const word of words) {
    const test = line ? `${line} ${word}` : word;
    if (ctx.measureText(test).width > maxWidth && line) {
      ctx.fillText(line, pad + 40, y);
      line = word;
      y += 40;
      lineCount++;
      if (lineCount >= 7) {
        line += "…";
        break;
      }
    } else {
      line = test;
    }
  }
  if (line) ctx.fillText(line, pad + 40, y);

  // Footer
  ctx.fillStyle = isLight ? "#71717a" : "#71717a";
  ctx.font = "500 20px system-ui, -apple-system, sans-serif";
  ctx.fillText("misty.sh", pad + 40, height - pad - 34);
}

export function ShareOnXDialog() {
  const open = useShareOnXStore((state) => state.open);
  const payload = useShareOnXStore((state) => state.payload);
  const close = useShareOnXStore((state) => state.close);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  const [title, setTitle] = useState("");
  const [excerpt, setExcerpt] = useState("");
  const [caption, setCaption] = useState("");
  const [redact, setRedact] = useState(true);

  useEffect(() => {
    if (!open || !payload) return;
    setTitle(payload.title || "Built with Misty");
    setExcerpt(payload.excerpt || "");
    setCaption(`Just shipped "${payload.title || "something new"}" with Misty!`);
  }, [open, payload]);

  const shownTitle = redact ? redactSensitive(title) : title;
  const shownExcerpt = redact ? redactSensitive(excerpt) : excerpt;

  useEffect(() => {
    if (!open || !canvasRef.current) return;
    drawCard(canvasRef.current, shownTitle, shownExcerpt, payload?.engineLabel ?? "");
  }, [open, payload?.engineLabel, shownExcerpt, shownTitle]);

  const copyImage = async () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
      if (!blob) throw new Error("Could not render image.");
      if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
        notify({ message: "Snapshot image copied to clipboard." });
        return;
      }
      throw new Error("Clipboard image copy isn't supported in this window.");
    } catch (cause) {
      notify({
        tone: "error",
        message:
          cause instanceof Error && cause.message
            ? cause.message
            : "Could not copy image — use Save PNG instead.",
      });
    }
  };

  const savePng = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.toBlob((blob) => {
      if (!blob) return;
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "misty-share.png";
      a.rel = "noopener";
      a.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 15_000);
    }, "image/png");
  };

  const openX = () => {
    const rawCaption = caption.trim();
    const safeCaption = rawCaption
      ? redact
        ? redactSensitive(rawCaption)
        : rawCaption
      : shownTitle;
    const tweetText = encodeURIComponent(safeCaption);
    void openExternalLink(`https://x.com/intent/tweet?text=${tweetText}`);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Share a picture on X</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Surface tone="none" edge="strong" radius="lg" className="overflow-hidden">
            <canvas ref={canvasRef} className="block aspect-video w-full" />
          </Surface>
          <div className="flex items-center justify-between gap-2">
            <Text size="caption" tone="muted">
              Copy or save the card image, then attach it to your post on X.
            </Text>
            <Button
              size="sm"
              variant={redact ? "secondary" : "quiet"}
              icon={Shield}
              onClick={() => setRedact((v) => !v)}
            >
              {redact ? "Auto-redact secrets & paths: On" : "Auto-redact: Off"}
            </Button>
          </div>
          <Input
            aria-label="Card heading"
            placeholder="Card title"
            value={title}
            onChange={(event) => setTitle(event.target.value)}
          />
          <Textarea
            rows={2}
            aria-label="Card summary"
            placeholder="What did the agent help you accomplish?"
            value={excerpt}
            onChange={(event) => setExcerpt(event.target.value)}
          />
          <Input
            aria-label="Post caption on X"
            placeholder="Caption for X post"
            value={caption}
            onChange={(event) => setCaption(event.target.value)}
          />
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" icon={Download} onClick={savePng}>
            Save PNG
          </Button>
          <Button variant="secondary" icon={Copy} onClick={() => void copyImage()}>
            Copy image
          </Button>
          <Button icon={ExternalLink} onClick={openX}>
            Post on X
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
