export type AttachmentKind = "gif" | "image" | "video" | "audio" | "pdf" | "text" | "file";

const IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "webp", "avif", "bmp", "ico", "heic", "heif"]);
const VIDEO_EXTS = new Set(["mp4", "webm", "mov", "m4v", "ogv"]);
const AUDIO_EXTS = new Set(["mp3", "wav", "m4a", "ogg", "opus", "flac", "aac", "weba"]);
const TEXT_EXTS = new Set([
  "txt",
  "md",
  "markdown",
  "json",
  "jsonc",
  "ts",
  "tsx",
  "js",
  "jsx",
  "mjs",
  "cjs",
  "go",
  "rs",
  "py",
  "sql",
  "css",
  "scss",
  "html",
  "htm",
  "xml",
  "yaml",
  "yml",
  "toml",
  "ini",
  "cfg",
  "conf",
  "env",
  "sh",
  "bash",
  "zsh",
  "csv",
  "tsv",
  "log",
  "diff",
  "patch",
  "c",
  "h",
  "cpp",
  "hpp",
  "java",
  "kt",
  "swift",
  "rb",
  "php",
]);

export function attachmentExtension(filename: string): string {
  const base = filename.split(/[\\/]/).pop() ?? "";
  const dot = base.lastIndexOf(".");
  if (dot <= 0 || dot === base.length - 1) return "";
  return base.slice(dot + 1).toLowerCase();
}

export function classifyAttachment(filename: string, mimeType?: string): AttachmentKind {
  const mime = ((mimeType ?? "").toLowerCase().split(";")[0] ?? "").trim();
  const ext = attachmentExtension(filename);

  if (mime === "image/gif" || ext === "gif") return "gif";
  if ((mime.startsWith("image/") && mime !== "image/svg+xml") || IMAGE_EXTS.has(ext))
    return "image";
  if (mime.startsWith("video/") || VIDEO_EXTS.has(ext)) return "video";
  if (mime.startsWith("audio/") || AUDIO_EXTS.has(ext)) return "audio";
  if (mime === "application/pdf" || ext === "pdf") return "pdf";
  if (
    mime.startsWith("text/") ||
    mime === "application/json" ||
    mime === "application/xml" ||
    mime === "application/javascript" ||
    mime === "application/x-yaml" ||
    mime === "image/svg+xml" ||
    TEXT_EXTS.has(ext)
  ) {
    return "text";
  }
  return "file";
}

export function formatAttachmentSize(bytes?: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
