export { formatBytes } from "@misty/work/files/fileKinds";

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
