export { formatBytes } from "@misty/work/files/file_kinds";

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
