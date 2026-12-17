// Adapted from T3 Code packages/client-runtime/src/textPaste.ts and
// apps/web/src/components/chat/{composerAttachmentFiles,useComposerAttachmentIntake}.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { maxMistyTextBytes } from "./misty_image_values";

export const PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES = 32 * 1024;

const textEncoder = new TextEncoder();

type PastedTextDisposition = "attachment" | "inline";

/** Non-Latin layouts (Cyrillic, Greek) report the typed letter; fall back to the physical key. */
function isVKey(event: { readonly key: string; readonly code?: string }): boolean {
  const key = event.key.toLowerCase();
  return /^[a-z]$/.test(key) ? key === "v" : event.code === "KeyV";
}

export function isPasteAsTextShortcut(
  event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey"> & {
    readonly code?: string;
  },
  macPlatform: boolean,
): boolean {
  return (
    isVKey(event) &&
    event.shiftKey &&
    !event.altKey &&
    (macPlatform ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey)
  );
}

/**
 * The threshold is byte-based: character counts substantially understate the
 * context cost of some Unicode-heavy clipboard contents.
 */
function pastedTextDisposition(input: {
  readonly text: string;
  readonly canAttach: boolean;
  readonly bypassAutoAttachment?: boolean;
}): PastedTextDisposition {
  if (input.bypassAutoAttachment || !input.canAttach || input.text.length === 0) {
    return "inline";
  }
  return input.text.length >= PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES ||
    textEncoder.encode(input.text).byteLength >= PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES
    ? "attachment"
    : "inline";
}

function nextPastedTextFileName(existingNames: ReadonlyArray<string>): string {
  const names = new Set(existingNames.map((name) => name.toLowerCase()));
  if (!names.has("pasted-text.txt")) {
    return "pasted-text.txt";
  }
  for (let sequence = 2; ; sequence += 1) {
    const candidate = `pasted-text-${sequence}.txt`;
    if (!names.has(candidate)) {
      return candidate;
    }
  }
}

// Read inert clipboard markup only to tell Copy Image from a rich text
// selection. Never insert it in the document or follow a clipboard URL.
function clipboardHtmlImageContent(html: string): "only-image" | "image-and-text" | "none" {
  if (!html) return "none";
  const template = document.createElement("template");
  template.innerHTML = html;
  const body = template.content;
  if (!body.querySelector("img")) return "none";
  return (body.textContent ?? "").trim() ? "image-and-text" : "only-image";
}

interface ComposerPaste {
  files: File[];
  inline: boolean;
}

/** Keep the native text selection, undo history and caret whenever the paste stays inline. */
export function composerPaste(
  clipboard: DataTransfer,
  existingNames: string[],
  available: number,
  bypassAutoAttachment: boolean,
  foldText: boolean,
): ComposerPaste {
  const files = Array.from(clipboard.files ?? []);
  const text = clipboard.getData?.("text/plain") ?? "";
  const inline = { files: [], inline: true };
  if (bypassAutoAttachment && text.length) return inline;
  if (!text.length) return { files, inline: !files.length };
  const images = files.filter((file) => file.type.startsWith("image/"));
  const html = images.length ? clipboardHtmlImageContent(clipboard.getData?.("text/html")) : "none";
  const names = new Set(files.map((file) => file.name));
  const lines = files.length ? text.split(/\r?\n/).filter(Boolean) : [];
  // Finder lists copied file names as text. A browser often supplies an image's URL too.
  if (html === "only-image" || (lines.length && lines.every((line) => names.has(line))))
    return { files, inline: false };
  // Word and Pages also provide a bitmap of copied text. Only attach pictures
  // when both text and pictures were part of the rich selection.
  const besideText = html === "image-and-text" ? images : [];
  const canAttach = foldText && available > besideText.length;
  if (pastedTextDisposition({ text, canAttach }) === "attachment" && text.trim()) {
    const name = nextPastedTextFileName([...existingNames, ...besideText.map((file) => file.name)]);
    const attachment = new File([text], name, { type: "text/plain" });
    if (attachment.size <= maxMistyTextBytes)
      return { files: [...besideText, attachment], inline: false };
  }
  return { files: besideText, inline: true };
}
