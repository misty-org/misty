// Local xterm surface for kitty graphics. The host owns
// layout, clipping around popups, and placement lifetimes. Keep pixels tied
// to this one authorized viewer, including during asynchronous PNG decode.
import type { Terminal } from "@xterm/xterm";
import { terminalRgb } from "./terminal_appearance";
import {
  terminalGraphicsStream,
  imagePixels,
  type ImageHeader,
  type Placement,
} from "./terminal_graphics_stream";

const cachePixels = imagePixels * 2;
const maxImages = 32;
const maxPlacements = 128;
const maxJobs = 2;
// Limit outstanding browser decodes even across disposed viewers. No image
// references, paths, identifiers or other session state are shared.
let pngJobs = 0;
type Texture = HTMLCanvasElement | ImageBitmap;
type ImageEntry = ImageHeader & { texture?: Texture };
type Screen = Pick<Terminal, "cols" | "rows"> &
  Partial<Pick<Terminal, "element" | "buffer" | "options" | "onWriteParsed" | "onRender">>;

// Ghostty placement_iterator_set in terminal/c/kitty_graphics.zig partitions
// placements below explicit backgrounds, below text and above text.
const textLayer = -0x40000000;

// Preserve the terminal's actual RGB values for OSC 11, automatic theme
// detection and inverse text. The opaque fill lives on the screen while
// xterm paints the glyphs directly above our negative placements.
function backdrop(term: Screen, screen: HTMLElement) {
  let previous: string | undefined;
  let transparent: string | undefined;
  const { backgroundColor, isolation } = screen.style;
  return {
    changed: () => transparent && term.options?.theme?.background !== transparent,
    show() {
      const options = term.options;
      const background = options?.theme?.background;
      if (!options?.allowTransparency || !background) return false;
      if (background === transparent) return true;
      const rgb = terminalRgb(background);
      if (!rgb || rgb.length !== 3) return false;
      previous = background;
      transparent = "rgba(" + rgb.join(",") + ",0)";
      screen.style.backgroundColor = background;
      screen.style.isolation = "isolate";
      options.theme = { ...options.theme, background: transparent };
      return true;
    },
    hide() {
      if (!transparent) return;
      const options = term.options;
      if (options?.theme?.background === transparent)
        options.theme = { ...options.theme, background: previous };
      screen.style.backgroundColor = backgroundColor;
      screen.style.isolation = isolation;
      transparent = previous = undefined;
    },
  };
}

function revealCells(
  term: Screen,
  ctx: CanvasRenderingContext2D,
  edgeX: (col: number) => number,
  edgeY: (row: number) => number,
  placements: Placement[],
  mode: "below-background" | "above-background" | "opaque",
) {
  const buffer = term.buffer?.active;
  if (!buffer) return;
  const cell = buffer.getNullCell();
  // Visit a cell at most once per layer regardless of overlap. The stream
  // bounds placements to the 500 x 250 desktop grid.
  for (let row = 0; row < Math.min(term.rows, 250); row++) {
    let left = term.cols;
    let right = 0;
    for (const p of placements) {
      if (p.z >= (mode === "below-background" ? textLayer : 0)) break;
      if (row < p.row || row >= p.row + p.rows) continue;
      left = Math.min(left, p.col);
      right = Math.max(right, p.col + p.cols);
    }
    if (left >= right) continue;
    const line = buffer.getLine(row);
    if (!line) continue;
    const top = edgeY(row);
    const height = edgeY(row + 1) - top;
    let start = left;
    for (let col = left; col < right; col++) {
      const value = line.getCell(col, cell);
      if (value) {
        // For an opaque ANSI cell, retain the middle layer on a blank
        // background and never cover occupied text. All default cells
        // already have the image behind xterm, including partial alpha.
        const preserve =
          mode === "below-background"
            ? !value.isBgDefault() || value.isInverse()
            : (mode === "above-background" && value.isBgDefault() && !value.isInverse()) ||
              !value.getWidth() ||
              (value.getCode() !== 0 && value.getCode() !== 32) ||
              value.isUnderline() ||
              value.isStrikethrough() ||
              value.isOverline();
        if (preserve) continue;
      }
      if (start < col) ctx.clearRect(edgeX(start), top, edgeX(col) - edgeX(start), height);
      start = col + 1;
    }
    if (start < right) ctx.clearRect(edgeX(start), top, edgeX(right) - edgeX(start), height);
  }
}

function release(texture?: Texture) {
  if (!texture) return;
  if ("close" in texture) texture.close();
  else texture.width = texture.height = 0;
}

// Decode static PNG pixels only. Reject a mismatched embedded canvas size
// before invoking a browser decoder. Exclude animation and metadata chunks.
function png(header: ImageHeader, bytes: Uint8Array<ArrayBuffer>) {
  const view = new DataView(bytes.buffer);
  if (
    bytes.length < 45 ||
    view.getUint32(0) !== 0x89504e47 ||
    view.getUint32(4) !== 0x0d0a1a0a ||
    view.getUint32(8) !== 13 ||
    view.getUint32(12) !== 0x49484452 ||
    view.getUint32(16) !== header.width ||
    view.getUint32(20) !== header.height
  )
    return;
  const parts = [bytes.subarray(0, 33)];
  let offset = 33;
  let data = false;
  for (let count = 0; count < 512 && offset + 12 <= bytes.length; count++) {
    const size = view.getUint32(offset);
    const type = String.fromCharCode(...bytes.subarray(offset + 4, offset + 8));
    const end = offset + size + 12;
    if (end > bytes.length || type === "acTL" || type === "IHDR") return;
    if (type === "IDAT") data = true;
    if (["PLTE", "tRNS", "IDAT", "IEND"].includes(type)) parts.push(bytes.subarray(offset, end));
    if (type === "IEND") {
      if (!data || size !== 0 || end !== bytes.length) return;
      return new Blob(parts, { type: "image/png" });
    }
    offset = end;
  }
}

function raw(doc: Document, header: ImageHeader, bytes: Uint8Array<ArrayBuffer>) {
  const bitmap = doc.createElement("canvas");
  bitmap.width = header.width;
  bitmap.height = header.height;
  const context = bitmap.getContext("2d");
  if (!context) return;
  const rgba = context.createImageData(header.width, header.height);
  if (header.format === 32) rgba.data.set(bytes);
  else {
    for (let i = 0, j = 0; i < bytes.length; i += 3, j += 4) {
      rgba.data[j] = bytes[i];
      rgba.data[j + 1] = bytes[i + 1];
      rgba.data[j + 2] = bytes[i + 2];
      rgba.data[j + 3] = 255;
    }
  }
  context.putImageData(rgba, 0, 0);
  return bitmap;
}

export function terminalGraphics(term: Screen) {
  const screen = term.element?.querySelector<HTMLElement>(".xterm-screen");
  if (!screen) return;
  const doc = screen.ownerDocument;
  const images = new Map<number, ImageEntry>();
  const placements = new Map<string, Placement>();
  const base = backdrop(term, screen);
  let used = 0;
  let frame: number | undefined;
  let layer: HTMLCanvasElement | undefined;
  let underlay: HTMLCanvasElement | undefined;
  let observer: ResizeObserver | undefined;
  function clearUnderlay() {
    underlay?.remove();
    release(underlay);
    underlay = undefined;
    base.hide();
  }
  function hide() {
    observer?.disconnect();
    observer = undefined;
    layer?.remove();
    release(layer);
    layer = undefined;
    clearUnderlay();
  }
  const paint = () => {
    frame = undefined;
    if (!screen.isConnected || !placements.size || term.buffer?.active.type !== "alternate") {
      hide();
      return;
    }
    // A complete upload may arrive before the hidden tab gets a size.
    // Track that first reveal even when no more PTY bytes follow.
    if (!observer) {
      observer = new ResizeObserver(schedule);
      observer.observe(screen);
    }
    const width = screen.clientWidth;
    const height = screen.clientHeight;
    if (!width || !height || !term.cols || !term.rows) return;
    const sorted = [...placements.values()].sort((a, b) => a.z - b.z);
    const below = sorted[0].z < 0 && base.show();
    if (!below) clearUnderlay();
    // A tiny uploaded texture may cover the viewport 128 times. Reduce
    // backing resolution for excessive overdraw, preserving every z layer.
    // xterm's glyphs and cell geometry are independent of this scale.
    const area = sorted.reduce((sum, p) => sum + p.cols * p.rows, 0);
    const overdraw = area / (term.cols * term.rows);
    const budget = Math.max(below ? 2 : 1, overdraw / 4);
    const scale = Math.min(
      1,
      4096 / width,
      4096 / height,
      Math.sqrt(cachePixels / (width * height * budget)),
    );
    if (!layer) {
      layer = doc.createElement("canvas");
      layer.inert = true;
      layer.setAttribute("aria-hidden", "true");
      layer.dataset.terminalGraphics = "";
      layer.style.cssText = "pointer-events:none;width:100%;height:100%;z-index:3";
      screen.appendChild(layer);
    }
    const w = Math.max(1, Math.floor(width * scale));
    const h = Math.max(1, Math.floor(height * scale));
    if (layer.width !== w) layer.width = w;
    if (layer.height !== h) layer.height = h;
    const ctx = layer.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, w, h);
    const cellX = w / term.cols;
    const cellY = h / term.rows;
    const edgeX = (n: number) => Math.round(n * cellX);
    const edgeY = (n: number) => Math.round(n * cellY);
    const draw = (p: Placement) => {
      const image = images.get(p.id);
      if (!image?.texture || p.col + p.cols > term.cols || p.row + p.rows > term.rows) return;
      const x = edgeX(p.col) + Math.round(p.offsetX * scale);
      const y = edgeY(p.row) + Math.round(p.offsetY * scale);
      const destW = edgeX(p.col + p.cols) - x;
      const destH = edgeY(p.row + p.rows) - y;
      if (destW <= 0 || destH <= 0) return;
      // Chromium can interpolate from outside the source crop, bleeding
      // pixels from the adjoining piece through a native popup's edge.
      ctx.imageSmoothingEnabled = p.w === image.width && p.h === image.height;
      ctx.drawImage(image.texture, p.x, p.y, p.w, p.h, x, y, destW, destH);
    };
    let index = 0;
    while (index < sorted.length && sorted[index].z < textLayer) draw(sorted[index++]);
    if (index) revealCells(term, ctx, edgeX, edgeY, sorted, "below-background");
    while (index < sorted.length && sorted[index].z < 0) draw(sorted[index++]);
    if (below) {
      if (!underlay) {
        underlay = doc.createElement("canvas");
        underlay.inert = true;
        underlay.setAttribute("aria-hidden", "true");
        underlay.dataset.terminalUnderlay = "";
        underlay.style.cssText = "pointer-events:none;width:100%;height:100%;z-index:-1";
        screen.prepend(underlay);
      }
      if (underlay.width !== w) underlay.width = w;
      if (underlay.height !== h) underlay.height = h;
      const back = underlay.getContext("2d");
      if (back) {
        back.clearRect(0, 0, w, h);
        back.drawImage(layer, 0, 0);
      } else clearUnderlay();
    }
    if (index)
      revealCells(term, ctx, edgeX, edgeY, sorted, underlay ? "above-background" : "opaque");
    while (index < sorted.length) draw(sorted[index++]);
  };
  function schedule() {
    if (frame === undefined) frame = requestAnimationFrame(paint);
  }
  function remove(id: number, key?: number) {
    if (key !== undefined) {
      if (placements.delete(id + ":" + key)) schedule();
      return;
    }
    const image = images.get(id);
    if (!image) return;
    used -= image.width * image.height;
    release(image.texture);
    images.delete(id);
    for (const [key, placement] of placements) if (placement.id === id) placements.delete(key);
    schedule();
  }
  const stream = terminalGraphicsStream({
    clear() {
      if (frame !== undefined) cancelAnimationFrame(frame);
      frame = undefined;
      hide();
      for (const image of images.values()) release(image.texture);
      images.clear();
      placements.clear();
      used = 0;
    },
    remove,
    upload(header, bytes) {
      const { id, width, height, format } = header;
      remove(id);
      if (format === 100 && (pngJobs >= maxJobs || typeof createImageBitmap !== "function")) return;
      const blob = format === 100 ? png(header, bytes) : undefined;
      if (format === 100 && !blob) return;
      while (images.size >= maxImages || used + width * height > cachePixels) {
        const oldest = images.keys().next();
        if (oldest.done) return;
        remove(oldest.value);
      }
      const entry: ImageEntry = { ...header };
      images.set(id, entry);
      used += width * height;
      if (!blob) {
        try {
          entry.texture = raw(doc, header, bytes);
        } catch {
          remove(id);
        }
        return;
      }
      pngJobs++;
      const decode = async () => {
        try {
          const bitmap = await createImageBitmap(blob);
          if (images.get(id) !== entry || bitmap.width !== width || bitmap.height !== height) {
            bitmap.close();
            return;
          }
          entry.texture = bitmap;
          schedule();
        } catch {
          if (images.get(id) === entry) remove(id);
        } finally {
          pngJobs--;
        }
      };
      void decode();
    },
    place(p) {
      const image = images.get(p.id);
      if (!image) return;
      const key = p.id + ":" + p.key;
      if (placements.size >= maxPlacements && !placements.has(key)) return;
      const w = p.w || image.width;
      const h = p.h || image.height;
      if (p.x + w > image.width || p.y + h > image.height || p.offsetX > 256 || p.offsetY > 256)
        return;
      placements.set(key, { ...p, w, h });
      schedule();
    },
  });
  // xterm may finish parsing a buffer switch after the initial paint.
  const switched = term.buffer?.onBufferChange?.(() => {
    if (placements.size) schedule();
  });
  // A damage frame can change text without sending a new image placement.
  const parsed = term.onWriteParsed?.(() => {
    for (const p of placements.values()) if (p.z < 0) return schedule();
  });
  const rendered = term.onRender?.(() => {
    if (base.changed()) schedule();
  });
  return {
    ...stream,
    dispose() {
      switched?.dispose();
      parsed?.dispose();
      rendered?.dispose();
      stream.clear();
    },
  };
}
