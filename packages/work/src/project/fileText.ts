export interface FileText {
  /** With plain line endings. `null` when the file is gone. */
  text: string | null;
  crlf: boolean;
}

export const normalizedText = (raw: string) => raw.replace(/\r\n/g, "\n");

/** A text with the line endings that `like` has throughout. */
export function withLineEndings(text: string, like: string): string {
  const windows = like.includes("\r\n") && !/(^|[^\r])\n/.test(like);
  return windows ? text.replace(/\n/g, "\r\n") : text;
}
