/** What the pictures and files in a task's words point to: a file attached to the task, or an artifact of its Space. */
export const taskFileScheme = "misty-file:";
export const artifactFileScheme = "misty-artifact:";

const imageTypes = /^image\/(apng|avif|gif|heic|heif|jpeg|png|webp)$/;
export const isImageType = (mime: string) => imageTypes.test(mime);

export interface UploadedTaskFile {
  id: string;
  name: string;
  image: boolean;
  source?: string;
}

const escapedName = (text: string) => text.replace(/[[\]()\\]/g, (match) => `\\${match}`);

/** A file as it stands in a task's words. */
export function taskFileMarkdown(file: UploadedTaskFile) {
  const name = escapedName(file.name);
  const source = file.source ?? `${taskFileScheme}${file.id}`;
  return file.image ? `![${name}](${source})` : `[${name}](${source})`;
}

/** A picture's title holds how wide it is drawn and its caption. */
export function readImageTitle(title: unknown): { width: number | null; caption: string } {
  const text = typeof title === "string" ? title : "";
  const sized = /^w=(\d{2,5})(?:\s+([\s\S]*))?$/.exec(text);
  if (!sized) return { width: null, caption: text.trim() };
  return { width: Number(sized[1]), caption: (sized[2] ?? "").trim() };
}

export function imageTitle(width: number | null, caption: string): string | null {
  const words = caption.trim();
  if (width) return words ? `w=${width} ${words}` : `w=${width}`;
  return words || null;
}

/** What was typed as a link, with https:// before it when it names nothing else. Empty stays empty. */
export function writtenHref(typed: string) {
  const raw = typed.trim();
  return !raw || /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
}
