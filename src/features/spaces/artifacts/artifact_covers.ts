import * as Y from "yjs";
import type { Artifact } from "./artifact_types";
import { artifactDisplayTitle, artifactVisualKind, artifactKind } from "./artifact_kinds";
import { loadCanvas } from "@/features/spaces/canvas/canvas_codec";

export type CoverKind =
  | "video"
  | "audio"
  | "image"
  | "docs"
  | "slides"
  | "sheets"
  | "whiteboard"
  | "canvas"
  | "note"
  | "pdf";

const COVER_W = 960;
const COVER_H = 336;
const PAPER_W = 500;
const PAPER_TOP = 30;
const INSET_X = 210;
const INSET_Y = 26;
const IMAGE_EDGE = 640;

const LIMITS: Record<CoverKind, number> = {
  video: 25_000_000,
  audio: 5_000_000,
  image: 12_000_000,
  docs: 25_000_000,
  slides: 40_000_000,
  sheets: 25_000_000,
  whiteboard: 15_000_000,
  canvas: 10_000_000,
  note: 2_000_000,
  pdf: 40_000_000,
};

const extensionOf = (name: string) => {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
};

export function coverKind(artifact: Pick<Artifact, "mime" | "name" | "size">): CoverKind | null {
  const kind = pickKind(artifact);
  return kind && artifact.size > 0 && artifact.size <= LIMITS[kind] ? kind : null;
}

function pickKind(artifact: Pick<Artifact, "mime" | "name">): CoverKind | null {
  const kind = artifactVisualKind(artifact);
  if (extensionOf(artifact.name) === "pdf" || artifact.mime.toLowerCase() === "application/pdf")
    return "pdf";
  if (kind !== "file") return kind;
  const fileKind = artifactKind(artifact);
  switch (fileKind) {
    case "audio":
      return fileKind;
    case "text":
    case "data":
      return "note";
    case "sheet":
      return "sheets";
    default:
      return null;
  }
}

export const coverTheme = () =>
  typeof document !== "undefined" && document.documentElement.dataset.theme === "light"
    ? "light"
    : "dark";

const themeColor = (name: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(name).trim();

function sheet(): { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D } {
  const canvas = document.createElement("canvas");
  canvas.width = COVER_W;
  canvas.height = COVER_H;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("No canvas to draw the cover on.");
  return { canvas, ctx };
}

function edge(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number) {
  ctx.strokeStyle = themeColor("--misty-theme-border");
  ctx.lineWidth = 2;
  ctx.strokeRect(x + 1, y + 1, w - 2, h - 2);
}

function asPicture(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) =>
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error("The cover couldn't be drawn."))),
      "image/webp",
      0.86,
    ),
  );
}

async function onPaper(
  picture: CanvasImageSource & { width: number; height: number },
): Promise<Blob> {
  const { canvas, ctx } = sheet();
  const height = Math.round((picture.height * PAPER_W) / picture.width);
  const x = (COVER_W - PAPER_W) / 2;
  ctx.drawImage(picture, x, PAPER_TOP, PAPER_W, height);
  edge(ctx, x, PAPER_TOP, PAPER_W, height + 4);
  return asPicture(canvas);
}

async function contained(
  picture: CanvasImageSource & { width: number; height: number },
  framed: boolean,
): Promise<Blob> {
  const { canvas, ctx } = sheet();
  const scale = Math.min(
    (COVER_W - INSET_X * 2) / picture.width,
    (COVER_H - INSET_Y * 2) / picture.height,
  );
  const w = Math.round(picture.width * scale);
  const h = Math.round(picture.height * scale);
  const x = Math.round((COVER_W - w) / 2);
  const y = Math.round((COVER_H - h) / 2);
  ctx.drawImage(picture, x, y, w, h);
  if (framed) edge(ctx, x, y, w, h);
  return asPicture(canvas);
}

async function bitmapOf(blob: Blob): Promise<ImageBitmap> {
  return createImageBitmap(blob);
}

async function imageCover(blob: Blob): Promise<Blob> {
  if (/^image\/(svg\+xml|gif)$/.test(blob.type) || typeof createImageBitmap !== "function")
    return blob;
  const bitmap = await bitmapOf(blob);
  const scale = Math.min(1, IMAGE_EDGE / Math.max(bitmap.width, bitmap.height));
  if (scale === 1) {
    bitmap.close();
    return blob;
  }
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const small = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, "image/webp", 0.85),
  );
  return small && small.size < blob.size ? small : blob;
}

async function videoCover(blob: Blob): Promise<Blob> {
  const video = document.createElement("video");
  const url = URL.createObjectURL(blob);
  video.muted = true;
  video.playsInline = true;
  try {
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Video frame unavailable.")), 10000);
      video.onerror = () => {
        clearTimeout(timer);
        reject(new Error("Video decoding failed."));
      };
      video.onloadedmetadata = () => {
        video.currentTime = Math.min(1, video.duration / 4);
      };
      const ready = () => {
        clearTimeout(timer);
        resolve();
      };
      if (typeof video.requestVideoFrameCallback === "function")
        video.requestVideoFrameCallback(ready);
      else video.onseeked = ready;
      video.preload = "auto";
      video.src = url;
    });
    const { canvas, ctx } = sheet();
    const scale = Math.min(COVER_W / video.videoWidth, COVER_H / video.videoHeight);
    canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
    canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
    ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
    return await asPicture(canvas);
  } finally {
    video.removeAttribute("src");
    video.load();
    URL.revokeObjectURL(url);
  }
}

async function audioCover(blob: Blob): Promise<Blob> {
  const decoder = new OfflineAudioContext(1, 1, 8000);
  const audio = await decoder.decodeAudioData(await blob.arrayBuffer());
  const samples = audio.getChannelData(0);
  const { canvas, ctx } = sheet();
  ctx.fillStyle = themeColor("--misty-theme-text-muted");
  const bars = 60;
  for (let i = 0; i < bars; i++) {
    let peak = 0;
    const end = Math.floor(((i + 1) * samples.length) / bars);
    for (let j = Math.floor((i * samples.length) / bars); j < end; j++)
      peak = Math.max(peak, Math.abs(samples[j]));
    const height = Math.max(5, Math.sqrt(peak) * (COVER_H - 2 * INSET_Y));
    ctx.fillRect(INSET_X + i * 9, (COVER_H - height) / 2, 5, height);
  }
  return asPicture(canvas);
}

async function docsCover(blob: Blob): Promise<Blob> {
  const { renderDocsCover } = await import("@misty/ui/docs/cover");
  const page = await bitmapOf(
    await renderDocsCover(new Uint8Array(await blob.arrayBuffer()), PAPER_W),
  );
  try {
    return await onPaper(page);
  } finally {
    page.close();
  }
}

async function slidesCover(blob: Blob): Promise<Blob> {
  const { renderSlidesCover } = await import("@misty/ui/slides/cover");
  const slide = await bitmapOf(
    await renderSlidesCover(new Uint8Array(await blob.arrayBuffer()), 640),
  );
  try {
    return await contained(slide, true);
  } finally {
    slide.close();
  }
}

async function sheetsCover(blob: Blob, name: string): Promise<Blob> {
  const { renderSheetsCover } = await import("@misty/ui/sheets/cover");
  const grid = await bitmapOf(
    await renderSheetsCover(
      new Uint8Array(await blob.arrayBuffer()),
      640,
      300,
      extensionOf(name) || "csv",
    ),
  );
  try {
    return await contained(grid, true);
  } finally {
    grid.close();
  }
}

async function pdfCover(blob: Blob): Promise<Blob> {
  const [pdfjs, worker] = await Promise.all([
    import("pdfjs-dist"),
    import("pdfjs-dist/build/pdf.worker.min.mjs?url"),
  ]);
  pdfjs.GlobalWorkerOptions.workerSrc ||= worker.default;
  const pdf = await pdfjs.getDocument({ data: new Uint8Array(await blob.arrayBuffer()) }).promise;
  try {
    const page = await pdf.getPage(1);
    const viewport = page.getViewport({ scale: PAPER_W / page.getViewport({ scale: 1 }).width });
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(viewport.width);
    canvas.height = Math.round(viewport.height);
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("No canvas to draw the cover on.");
    await page.render({ canvasContext: ctx, viewport }).promise;
    return await onPaper(canvas);
  } finally {
    void pdf.destroy();
  }
}

async function whiteboardCover(blob: Blob): Promise<Blob> {
  const parsed = JSON.parse(await blob.text()) as {
    elements?: unknown[];
    appState?: { viewBackgroundColor?: string };
    files?: Record<string, unknown>;
  };
  const elements = (parsed.elements ?? []).filter(
    (element) =>
      element && typeof element === "object" && !(element as { isDeleted?: boolean }).isDeleted,
  );
  const { canvas, ctx } = sheet();
  const width = COVER_W - INSET_X * 2;
  const height = COVER_H - INSET_Y * 2;
  ctx.fillStyle = "#fff";
  const background = parsed.appState?.viewBackgroundColor;
  if (background && background !== "transparent") ctx.fillStyle = background;
  ctx.fillRect(INSET_X, INSET_Y, width, height);
  ctx.fillStyle = "rgba(80, 90, 115, 0.22)";
  for (let x = INSET_X + 14; x < INSET_X + width; x += 24)
    for (let y = INSET_Y + 10; y < INSET_Y + height; y += 24) ctx.fillRect(x, y, 3, 3);
  if (elements.length) {
    const { exportToCanvas } = await import("@excalidraw/excalidraw");
    const drawn = await exportToCanvas({
      elements: elements as Parameters<typeof exportToCanvas>[0]["elements"],
      files: (parsed.files ?? null) as Parameters<typeof exportToCanvas>[0]["files"],
      appState: { exportBackground: false, exportWithDarkMode: false },
      maxWidthOrHeight: COVER_W,
      exportPadding: 8,
    });
    const scale = Math.min((width - 30) / drawn.width, (height - 30) / drawn.height);
    const w = drawn.width * scale,
      h = drawn.height * scale;
    ctx.drawImage(drawn, (COVER_W - w) / 2, (COVER_H - h) / 2, w, h);
  }
  edge(ctx, INSET_X, INSET_Y, width, height);
  return asPicture(canvas);
}

interface Block {
  heading: boolean;
  text: string;
}

function textOf(node: Y.XmlElement | Y.XmlText | Y.XmlHook): string {
  if (node instanceof Y.XmlText)
    return node
      .toDelta()
      .map((part: { insert?: unknown }) => (typeof part.insert === "string" ? part.insert : ""))
      .join("");
  if (node instanceof Y.XmlElement) {
    const label =
      node.getAttribute("label") || node.getAttribute("title") || node.getAttribute("alt");
    return node.toArray().map(textOf).join(" ") || String(label ?? "");
  }
  return "";
}

function blocksOf(node: Y.XmlElement | Y.XmlText | Y.XmlHook): Block[] {
  if (!(node instanceof Y.XmlElement)) return [];
  const name = node.nodeName;
  if (
    /list$/i.test(name) ||
    name === "columns" ||
    name === "column" ||
    name === "toggle" ||
    name === "callout"
  )
    return node.toArray().flatMap(blocksOf);
  const text = textOf(node).replace(/\s+/g, " ").trim();
  return text ? [{ heading: name === "heading", text }] : [];
}

function canvasPage(name: string, text: string): { title: string; blocks: Block[] } {
  const doc = new Y.Doc();
  try {
    loadCanvas(doc, text);
    const title =
      String(doc.getMap<unknown>("meta").get("title") ?? "").trim() || artifactDisplayTitle(name);
    const blocks = doc.getXmlFragment("content").toArray().flatMap(blocksOf);
    return { title, blocks };
  } finally {
    doc.destroy();
  }
}

function notePage(name: string, text: string): { title: string; blocks: Block[] } {
  const blocks = text
    .slice(0, 16000)
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .slice(0, 40)
    .map((line) => ({
      heading: /^#{1,6}\s/.test(line),
      text: line.replace(/^#{1,6}\s+|^[-*+]\s+|^>\s?|^\d+\.\s+/, "").replace(/[*_`]/g, ""),
    }));
  return { title: artifactDisplayTitle(name), blocks };
}

function wrap(ctx: CanvasRenderingContext2D, text: string, width: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of text.slice(0, 1500).split(" ")) {
    const next = line ? `${line} ${word}` : word;
    if (ctx.measureText(next).width > width && line) {
      lines.push(line);
      line = word;
    } else line = next;
  }
  if (line) lines.push(line);
  return lines;
}

async function textCover(page: { title: string; blocks: Block[] }): Promise<Blob> {
  if (!page.title && !page.blocks.length) throw new Error("Nothing to draw.");
  await document.fonts?.ready;
  const { canvas, ctx } = sheet();
  const x = (COVER_W - PAPER_W) / 2;
  ctx.fillStyle = themeColor("--misty-theme-border");
  ctx.fillRect(x, PAPER_TOP, PAPER_W, COVER_H);
  edge(ctx, x, PAPER_TOP, PAPER_W, COVER_H);
  const inner = PAPER_W - 72;
  let y = PAPER_TOP + 52;
  if (page.title) {
    ctx.font = "600 32px Inter, system-ui, sans-serif";
    ctx.fillStyle = themeColor("--misty-theme-text-bright");
    for (const line of wrap(ctx, page.title, inner).slice(0, 2)) {
      ctx.fillText(line, x + 36, y, inner);
      y += 40;
    }
    y += 10;
  }
  for (const block of page.blocks) {
    if (y > COVER_H) break;
    ctx.font = block.heading
      ? "600 23px Inter, system-ui, sans-serif"
      : "18px Inter, system-ui, sans-serif";
    ctx.fillStyle = themeColor(`--misty-theme-text${block.heading ? "-bright" : ""}`);
    const step = block.heading ? 32 : 27;
    if (block.heading) y += 6;
    for (const line of wrap(ctx, block.text, inner)) {
      if (y > COVER_H) break;
      ctx.fillText(line, x + 36, y, inner);
      y += step;
    }
    y += 6;
  }
  return asPicture(canvas);
}

/** The picture a card shows for an artifact: the thing itself, drawn from its saved bytes. */
export async function drawCover(
  kind: CoverKind,
  artifact: Pick<Artifact, "name">,
  blob: Blob,
): Promise<Blob> {
  switch (kind) {
    case "video":
      return videoCover(blob);
    case "audio":
      return audioCover(blob);
    case "image":
      return imageCover(blob);
    case "docs":
      return docsCover(blob);
    case "slides":
      return slidesCover(blob);
    case "sheets":
      return sheetsCover(blob, artifact.name);
    case "pdf":
      return pdfCover(blob);
    case "whiteboard":
      return whiteboardCover(blob);
    case "canvas":
      return textCover(canvasPage(artifact.name, await blob.text()));
    case "note":
      return textCover(notePage(artifact.name, await blob.text()));
  }
}
