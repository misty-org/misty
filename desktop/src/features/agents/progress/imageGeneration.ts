import type { ProgressTool } from "@misty/agent-kit/progress/progressTimeline";
import { tookText } from "@misty/agent-kit/progress/stepView";
import { usageLimitNotice } from "@misty/agent-kit/progress/usageLimits";
import { readWebFile } from "@api/client/webFile";
import { safeTauriAssetUrl } from "@shared/platform/tauri";

type Fields = Record<string, unknown>;

const IMAGE_TOOL_PATTERN =
  /^(?:.*__)?(?:image[_\s-]?gen(?:eration)?|generate[_\s-]?image|create[_\s-]?image|dalle)$/i;

/** Returns true when a progress tool item represents an image generation call. */
export function isImageGenerationTool(name: string): boolean {
  return IMAGE_TOOL_PATTERN.test(name.trim());
}

type CardStatus = "generating" | "partial" | "completed" | "failed" | "stopped";

export interface ResolvedImage {
  readonly id: string;
  readonly src: string;
  readonly localPath?: string;
  readonly filename: string;
}

export interface ParsedImageGeneration {
  readonly status: CardStatus;
  readonly prompt: string;
  readonly aspectRatio: number;
  readonly aspectRatioLabel: string;
  readonly resolutionLabel: string;
  readonly images: readonly ResolvedImage[];
  readonly failureReason: string;
  readonly durationLabel: string;
  readonly transparentBackground: boolean;
}

function asFields(value: unknown): Fields {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Fields) : {};
}

function firstString(fields: Fields, keys: readonly string[]): string {
  for (const key of keys) {
    const value = fields[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

function firstPositiveNumber(fields: Fields, keys: readonly string[]): number | undefined {
  for (const key of keys) {
    const value = fields[key];
    if (typeof value === "number" && Number.isFinite(value) && value > 0) return value;
    if (typeof value === "string") {
      const parsed = Number(value);
      if (Number.isFinite(parsed) && parsed > 0) return parsed;
    }
  }
  return undefined;
}

export function simplifyAspectRatio(
  width: number,
  height: number,
): { ratio: number; label: string } {
  const ratio = Math.min(2.5, Math.max(0.4, width / height));
  const common: ReadonlyArray<[number, string]> = [
    [1, "1:1"],
    [4 / 3, "4:3"],
    [3 / 4, "3:4"],
    [3 / 2, "3:2"],
    [2 / 3, "2:3"],
    [16 / 9, "16:9"],
    [9 / 16, "9:16"],
    [21 / 9, "21:9"],
    [5 / 4, "5:4"],
    [4 / 5, "4:5"],
  ];
  for (const [target, label] of common) {
    if (Math.abs(width / height - target) <= 0.03) {
      return { ratio, label };
    }
  }
  const roundedW = Math.round(width);
  const roundedH = Math.round(height);
  if (roundedW > 0 && roundedH > 0) {
    let a = roundedW;
    let b = roundedH;
    while (b !== 0) {
      const t = b;
      b = a % b;
      a = t;
    }
    const sw = Math.round(roundedW / a);
    const sh = Math.round(roundedH / a);
    if (sw <= 32 && sh <= 32) return { ratio, label: `${sw}:${sh}` };
  }
  return { ratio, label: `${Math.round(width)}×${Math.round(height)}` };
}

function parseAspectRatioHint(
  raw: string,
): { ratio: number; label: string; dimensions: string } | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const match = /^(\d+(?:\.\d+)?)\s*([:x×])\s*(\d+(?:\.\d+)?)$/i.exec(trimmed);
  if (!match) return null;
  const width = Number(match[1]);
  const sep = match[2]!;
  const height = Number(match[3]);
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return null;
  const simplified = simplifyAspectRatio(width, height);
  const dimensions = sep === ":" ? "" : `${Math.round(width)} × ${Math.round(height)}`;
  return {
    ratio: simplified.ratio,
    label: sep === ":" ? `${width}:${height}` : simplified.label,
    dimensions,
  };
}

const SAFE_RASTER_DATA_URL =
  /^data:image\/(?:png|jpeg|jpg|webp|gif|avif);base64,[A-Za-z0-9+/=\s]+$/i;

function sniffBase64ImageSrc(raw: string): string | null {
  const cleaned = raw.trim();
  if (!cleaned) return null;
  if (SAFE_RASTER_DATA_URL.test(cleaned)) return cleaned;
  if (/^blob:/i.test(cleaned)) return cleaned;
  if (/^asset:\/\//i.test(cleaned) || /^https?:\/\/asset\.localhost\//i.test(cleaned)) {
    return cleaned;
  }
  // Reject non-raster data URLs (such as SVG) or executable schemes.
  if (/^(?:data:|javascript:|vbscript:)/i.test(cleaned)) return null;
  // Detect raw base64-encoded raster payloads returned by image generation APIs.
  if (cleaned.length >= 64 && /^[A-Za-z0-9+/=\s]+$/.test(cleaned.slice(0, 128))) {
    const head = cleaned.replace(/\s+/g, "").slice(0, 12);
    if (head.startsWith("iVBORw0KGgo")) return `data:image/png;base64,${cleaned}`;
    if (head.startsWith("/9j/")) return `data:image/jpeg;base64,${cleaned}`;
    if (head.startsWith("UklGR")) return `data:image/webp;base64,${cleaned}`;
    if (head.startsWith("R0lGOD")) return `data:image/gif;base64,${cleaned}`;
  }
  return null;
}

function filenameFromPath(path: string, fallback: string): string {
  const part = path.split(/[\\/]/).filter(Boolean).pop();
  return part || fallback;
}

function slugFilename(prompt: string, index: number): string {
  const slug = prompt
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
  const suffix = index > 0 ? `-${index + 1}` : "";
  return `${slug || "generated-image"}${suffix}.png`;
}

function parseFailure(step: ProgressTool, resultFields: Fields): string {
  const limit = usageLimitNotice(step.error);
  if (limit) return limit;
  const failure = asFields(resultFields.failure);
  if (failure.type === "usageLimitExceeded") {
    const resetsAt = typeof failure.resetsAt === "number" ? failure.resetsAt : undefined;
    if (resetsAt) {
      const date = new Date(resetsAt > 1e12 ? resetsAt : resetsAt * 1000);
      if (Number.isFinite(date.getTime())) {
        return `Image generation limit reached. Resets at ${date.toLocaleTimeString([], {
          hour: "numeric",
          minute: "2-digit",
        })}.`;
      }
    }
    return "Image generation limit reached.";
  }
  const err = firstString(resultFields, ["error", "message"]) || step.error?.trim() || "";
  return err || "Image generation didn’t finish.";
}

export function parseImageGenerationStep(step: ProgressTool, live: boolean): ParsedImageGeneration {
  const args = asFields(step.args);
  const resultFields = asFields(step.result);

  const prompt =
    firstString(resultFields, ["revisedPrompt", "revised_prompt", "prompt"]) ||
    firstString(args, ["revisedPrompt", "revised_prompt", "prompt", "description"]) ||
    step.title?.trim() ||
    "";

  const width =
    firstPositiveNumber(resultFields, ["width"]) ?? firstPositiveNumber(args, ["width"]);
  const height =
    firstPositiveNumber(resultFields, ["height"]) ?? firstPositiveNumber(args, ["height"]);
  const ratioText =
    firstString(resultFields, ["aspectRatio", "aspect_ratio", "size"]) ||
    firstString(args, ["aspectRatio", "aspect_ratio", "size"]);

  let aspectRatio = 1;
  let aspectRatioLabel = "";
  let resolutionLabel = "";
  if (width && height) {
    const simplified = simplifyAspectRatio(width, height);
    aspectRatio = simplified.ratio;
    aspectRatioLabel = simplified.label;
    resolutionLabel = `${Math.round(width)} × ${Math.round(height)}`;
  } else if (ratioText) {
    const parsed = parseAspectRatioHint(ratioText);
    if (parsed) {
      aspectRatio = parsed.ratio;
      aspectRatioLabel = parsed.label;
      resolutionLabel = parsed.dimensions;
    }
  }

  const images: ResolvedImage[] = [];
  const seen = new Set<string>();
  const addLocalPath = (path: string) => {
    const trimmed = path.trim();
    if (!trimmed || seen.has(trimmed)) return;
    seen.add(trimmed);
    const direct = sniffBase64ImageSrc(trimmed);
    const src = direct ?? safeTauriAssetUrl(trimmed);
    images.push({
      id: `${step.id}:path:${images.length}`,
      src,
      localPath: direct ? undefined : trimmed,
      filename: direct
        ? slugFilename(prompt, images.length)
        : filenameFromPath(trimmed, slugFilename(prompt, images.length)),
    });
  };
  const addEncodedOrUrl = (raw: string) => {
    const src = sniffBase64ImageSrc(raw);
    if (!src || seen.has(src)) return;
    seen.add(src);
    images.push({
      id: `${step.id}:data:${images.length}`,
      src,
      filename: slugFilename(prompt, images.length),
    });
  };

  for (const picture of step.pictures ?? []) {
    if (typeof picture === "string") addLocalPath(picture);
  }
  const savedPath = firstString(resultFields, ["savedPath", "saved_path", "path", "filePath"]);
  if (savedPath) addLocalPath(savedPath);

  const inlineCandidates = [
    resultFields.partialImage,
    resultFields.partial_image,
    resultFields.preview,
    resultFields.result,
    resultFields.b64_json,
    resultFields.imageBase64,
    resultFields.image_base64,
    resultFields.dataUrl,
    typeof step.result === "string" ? step.result : undefined,
  ];
  for (const candidate of inlineCandidates) {
    if (typeof candidate === "string") addEncodedOrUrl(candidate);
  }

  const rawStatus = firstString(resultFields, ["status"]).toLowerCase();
  const hasFailure =
    step.state === "failed" ||
    rawStatus === "failed" ||
    rawStatus === "error" ||
    Boolean(resultFields.failure);
  const isStopped =
    rawStatus === "cancelled" || rawStatus === "canceled" || rawStatus === "interrupted";
  const isRunning =
    (live && step.state === "running") ||
    rawStatus === "in_progress" ||
    rawStatus === "generating" ||
    rawStatus === "partial_image" ||
    rawStatus === "pending";

  let status: CardStatus;
  if (hasFailure) {
    status = "failed";
  } else if (isStopped) {
    status = "stopped";
  } else if (isRunning) {
    status = images.length > 0 ? "partial" : "generating";
  } else if (images.length > 0) {
    status = "completed";
  } else if (!live) {
    status = "failed";
  } else {
    status = "generating";
  }

  const transparentBackground = Boolean(
    resultFields.transparentBackground ??
    resultFields.transparent_background ??
    args.transparentBackground ??
    args.transparent_background,
  );

  return {
    status,
    prompt,
    aspectRatio,
    aspectRatioLabel,
    resolutionLabel,
    images,
    failureReason: status === "failed" ? parseFailure(step, resultFields) : "",
    durationLabel:
      status === "completed" && step.durationMs && step.durationMs >= 1000
        ? tookText(step.durationMs)
        : "",
    transparentBackground,
  };
}

export async function downloadImage(image: ResolvedImage): Promise<void> {
  try {
    const url = URL.createObjectURL(await readWebFile(image.src));
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = image.filename;
    anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  } catch {
    const anchor = document.createElement("a");
    anchor.href = image.src;
    anchor.download = image.filename;
    anchor.click();
  }
}
