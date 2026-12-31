import { createDeviceSetting } from "@/shared/lib/deviceSetting";

export const useSensitiveImageBlur = createDeviceSetting<boolean>({
  scope: "social.blur_sensitive_images",
  defaults: true,
});

const analysisCache = new Map<string, boolean>();
const inFlight = new Map<string, Promise<boolean>>();

/**
 * Fully on-device sensitive-image screen running in a tiny offscreen canvas (never sends pixels
 * over the network). Evaluates skin-tone exposure in YCbCr + HSV color spaces across the center
 * region and full frame, plus connected skin-cluster density to distinguish portraits/selfies from
 * high-exposure nudity while keeping false positives low on UI screenshots and charts.
 */
export function analyzeSensitiveImage(blobUrl: string): Promise<boolean> {
  const cached = analysisCache.get(blobUrl);
  if (cached !== undefined) return Promise.resolve(cached);
  const running = inFlight.get(blobUrl);
  if (running) return running;

  const task = new Promise<boolean>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const flagged = scoreImageElement(img);
        analysisCache.set(blobUrl, flagged);
        resolve(flagged);
      } catch {
        analysisCache.set(blobUrl, false);
        resolve(false);
      } finally {
        inFlight.delete(blobUrl);
      }
    };
    img.onerror = () => {
      analysisCache.set(blobUrl, false);
      inFlight.delete(blobUrl);
      resolve(false);
    };
    img.src = blobUrl;
  });

  inFlight.set(blobUrl, task);
  return task;
}

function scoreImageElement(img: HTMLImageElement): boolean {
  const maxDim = 96;
  const naturalW = img.naturalWidth || img.width;
  const naturalH = img.naturalHeight || img.height;
  if (naturalW < 32 || naturalH < 32) return false;
  const scale = Math.min(1, maxDim / Math.max(naturalW, naturalH));
  const w = Math.max(16, Math.round(naturalW * scale));
  const h = Math.max(16, Math.round(naturalH * scale));

  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return false;
  ctx.drawImage(img, 0, 0, w, h);
  const { data } = ctx.getImageData(0, 0, w, h);

  const mask = new Uint8Array(w * h);
  let totalOpaque = 0;
  let skinPixels = 0;
  let centerOpaque = 0;
  let centerSkin = 0;
  let highEdgeCount = 0;

  const cx0 = Math.floor(w * 0.15);
  const cx1 = Math.ceil(w * 0.85);
  const cy0 = Math.floor(h * 0.15);
  const cy1 = Math.ceil(h * 0.85);

  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const idx = (y * w + x) * 4;
      const a = data[idx + 3] ?? 255;
      if (a < 200) continue;
      totalOpaque++;
      const inCenter = x >= cx0 && x < cx1 && y >= cy0 && y < cy1;
      if (inCenter) centerOpaque++;

      const r = data[idx] ?? 0;
      const g = data[idx + 1] ?? 0;
      const b = data[idx + 2] ?? 0;

      if (x > 0) {
        const prev = idx - 4;
        const lumDiff =
          Math.abs(
            r * 299 +
              g * 587 +
              b * 114 -
              ((data[prev] ?? 0) * 299 + (data[prev + 1] ?? 0) * 587 + (data[prev + 2] ?? 0) * 114),
          ) / 1000;
        if (lumDiff > 35) highEdgeCount++;
      }

      if (isSkinPixel(r, g, b)) {
        mask[y * w + x] = 1;
        skinPixels++;
        if (inCenter) centerSkin++;
      }
    }
  }

  if (totalOpaque < 128 || centerOpaque < 64) return false;

  const edgeRatio = highEdgeCount / totalOpaque;
  if (edgeRatio > 0.24) return false;

  const skinRatio = skinPixels / totalOpaque;
  const centerSkinRatio = centerSkin / centerOpaque;
  if (skinRatio < 0.36 || centerSkinRatio < 0.42) return false;

  const largestComponent = largestConnectedRegion(mask, w, h);
  const largestRatio = largestComponent / totalOpaque;
  return (
    largestRatio >= 0.28 && (skinRatio >= 0.44 || (skinRatio >= 0.36 && centerSkinRatio >= 0.52))
  );
}

function isSkinPixel(r: number, g: number, b: number): boolean {
  const rgbOk =
    r > 95 &&
    g > 40 &&
    b > 20 &&
    Math.max(r, g, b) - Math.min(r, g, b) > 15 &&
    Math.abs(r - g) > 15 &&
    r > g &&
    r > b;
  if (!rgbOk) return false;

  const cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b;
  const cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b;
  return cb >= 77 && cb <= 127 && cr >= 133 && cr <= 173;
}

function largestConnectedRegion(mask: Uint8Array, w: number, h: number): number {
  const visited = new Uint8Array(w * h);
  const queue = new Int32Array(w * h);
  let largest = 0;

  for (let i = 0; i < w * h; i++) {
    if (!mask[i] || visited[i]) continue;
    let head = 0;
    let tail = 0;
    queue[tail++] = i;
    visited[i] = 1;
    while (head < tail) {
      const cur = queue[head++]!;
      const x = cur % w;
      const y = (cur - x) / w;
      if (x > 0) {
        const n = cur - 1;
        if (mask[n] && !visited[n]) {
          visited[n] = 1;
          queue[tail++] = n;
        }
      }
      if (x + 1 < w) {
        const n = cur + 1;
        if (mask[n] && !visited[n]) {
          visited[n] = 1;
          queue[tail++] = n;
        }
      }
      if (y > 0) {
        const n = cur - w;
        if (mask[n] && !visited[n]) {
          visited[n] = 1;
          queue[tail++] = n;
        }
      }
      if (y + 1 < h) {
        const n = cur + w;
        if (mask[n] && !visited[n]) {
          visited[n] = 1;
          queue[tail++] = n;
        }
      }
    }
    if (tail > largest) largest = tail;
  }
  return largest;
}
