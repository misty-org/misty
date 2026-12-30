const TOKEN = /\b(?:bearer\s+)?[A-Za-z0-9_-]{20,}\b/gi;
const EMAIL = /\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b/gi;
const WINDOWS_PATH = /\b[A-Za-z]:\\(?:[^\s\\]+\\)*[^\s\\]*/g;
const UNIX_PATH = /(?:^|\s)(\/(?:Users|home|var|tmp|Volumes|mnt|media)\/[^\s]*)/g;
const URL_VALUE = /https?:\/\/[^\s]+/gi;
const FILE_NAME =
  /\b[^\s/\\]+\.(?:txt|pdf|docx?|xlsx?|pptx?|csv|tsv|png|jpe?g|gif|webp|zip|rar|7z|md)\b/gi;

export function redactText(value: string): string {
  return value
    .replace(URL_VALUE, redactUrl)
    .replace(EMAIL, "[REDACTED_USER_DATA]")
    .replace(WINDOWS_PATH, "[REDACTED_PATH]")
    .replace(UNIX_PATH, (match) => `${match.startsWith(" ") ? " " : ""}[REDACTED_PATH]`)
    .replace(TOKEN, "[REDACTED_TOKEN]")
    .replace(FILE_NAME, "[REDACTED_USER_DATA]");
}

function redactUrl(value: string): string {
  try {
    const parsed = new URL(value);
    return parsed.pathname.startsWith("/assets/")
      ? `${parsed.origin}${parsed.pathname}`
      : "[REDACTED_REQUEST]";
  } catch {
    return "[REDACTED_REQUEST]";
  }
}
