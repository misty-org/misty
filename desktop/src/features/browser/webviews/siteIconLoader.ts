import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

type SiteIconTone = "dark" | "light" | "mixed";

interface SiteIconImage {
  src: string;
  tone: SiteIconTone;
}

const VISIBLE_SHARE = 0.12;
const COLORFUL = 0.4;
const ART_ALPHA = 16;
const MAX_SIDE = 64;
const CACHE_SIZE = 256;
const RETRY_AFTER_MS = 5 * 60 * 1000;

export function siteIconTone(pixels: ArrayLike<number>): SiteIconTone {
  let drawn = 0;
  let showsOnDark = 0;
  let showsOnLight = 0;
  for (let index = 0; index + 3 < pixels.length; index += 4) {
    if (pixels[index + 3] < 64) continue;
    drawn += 1;
    const red = pixels[index];
    const green = pixels[index + 1];
    const blue = pixels[index + 2];
    const luminance = (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
    const colorful = (Math.max(red, green, blue) - Math.min(red, green, blue)) / 255 >= COLORFUL;
    if (colorful || luminance >= 0.25) showsOnDark += 1;
    if (colorful || luminance <= 0.75) showsOnLight += 1;
  }
  if (!drawn) return "mixed";
  if (showsOnDark / drawn < VISIBLE_SHARE) return "dark";
  if (showsOnLight / drawn < VISIBLE_SHARE) return "light";
  return "mixed";
}

export function artBounds(pixels: ArrayLike<number>, width: number, height: number) {
  let left = width;
  let top = height;
  let right = -1;
  let bottom = -1;
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      if (pixels[(y * width + x) * 4 + 3] < ART_ALPHA) continue;
      if (x < left) left = x;
      if (x > right) right = x;
      if (y < top) top = y;
      if (y > bottom) bottom = y;
    }
  }
  if (right < 0) return null;
  return { left, top, right: right + 1, bottom: bottom + 1 };
}

function trimmed(canvas: HTMLCanvasElement, pixels: ArrayLike<number>): HTMLCanvasElement {
  const bounds = artBounds(pixels, canvas.width, canvas.height);
  if (!bounds) return canvas;
  const side = Math.max(bounds.right - bounds.left, bounds.bottom - bounds.top);
  if (side >= Math.max(canvas.width, canvas.height)) return canvas;
  const square = document.createElement("canvas");
  square.width = side;
  square.height = side;
  const context = square.getContext("2d");
  if (!context) return canvas;
  const left = (bounds.left + bounds.right - side) / 2;
  const top = (bounds.top + bounds.bottom - side) / 2;
  context.drawImage(canvas, -left, -top);
  return square;
}

function prepared(src: string): Promise<SiteIconImage | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onerror = () => resolve(null);
    image.onload = () => {
      try {
        const scale = Math.min(1, MAX_SIDE / Math.max(image.naturalWidth, image.naturalHeight, 1));
        const width = Math.max(1, Math.round((image.naturalWidth || MAX_SIDE) * scale));
        const height = Math.max(1, Math.round((image.naturalHeight || MAX_SIDE) * scale));
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        const context = canvas.getContext("2d");
        if (!context) throw new Error("no canvas");
        context.drawImage(image, 0, 0, width, height);
        const { data } = context.getImageData(0, 0, width, height);
        const art = trimmed(canvas, data);
        resolve({ src: art.toDataURL("image/png"), tone: siteIconTone(data) });
      } catch {
        resolve({ src, tone: "mixed" });
      }
    };
    image.src = src;
  });
}

const known = new Map<string, { image: SiteIconImage | null; at: number }>();
const loading = new Map<string, Promise<SiteIconImage | null>>();

function loadsDirectly(url: string): boolean {
  return !hasTauriInternals() || !/^https?:/i.test(url);
}

export function knownSiteIcon(url: string): SiteIconImage | null | undefined {
  if (loadsDirectly(url)) return { src: url, tone: "mixed" };
  const entry = known.get(url);
  if (!entry) return undefined;
  if (!entry.image && Date.now() - entry.at > RETRY_AFTER_MS) {
    known.delete(url);
    return undefined;
  }
  return entry.image;
}

function remember(url: string, image: SiteIconImage | null) {
  known.delete(url);
  known.set(url, { image, at: Date.now() });
  if (known.size > CACHE_SIZE) known.delete(known.keys().next().value as string);
}

export function loadSiteIcon(url: string): Promise<SiteIconImage | null> {
  const current = knownSiteIcon(url);
  if (current !== undefined) return Promise.resolve(current);
  const running = loading.get(url);
  if (running) return running;
  const load = invoke<string>("browser_site_icon", { url })
    .then(prepared)
    .catch((error: unknown): SiteIconImage | null =>
      String(error).includes("private_address") ? { src: privateIcon(url), tone: "mixed" } : null,
    )
    .then((image) => {
      remember(url, image);
      loading.delete(url);
      return image;
    });
  loading.set(url, load);
  return load;
}

function privateIcon(url: string): string {
  try {
    const parsed = new URL(url);
    return parsed.pathname === "/" && !parsed.search ? `${parsed.origin}/favicon.ico` : url;
  } catch {
    return url;
  }
}

function pageSource(url: string): string {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? `${parsed.origin}/` : url;
  } catch {
    return url;
  }
}

export function knownPageIcon(url: string, reported?: string): SiteIconImage | null | undefined {
  if (reported) {
    const found = knownSiteIcon(reported);
    if (found) return found;
  }
  return knownSiteIcon(pageSource(url));
}

export async function loadPageIcon(url: string, reported?: string): Promise<SiteIconImage | null> {
  const origin = pageSource(url);
  if (reported) {
    const found = await loadSiteIcon(reported);
    if (found) {
      if (!loadsDirectly(origin) && !known.get(origin)?.image) remember(origin, found);
      return found;
    }
  }
  return loadSiteIcon(origin);
}
