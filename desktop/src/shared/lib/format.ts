export { formatBytes } from "@misty/core/files/fileKinds";

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
