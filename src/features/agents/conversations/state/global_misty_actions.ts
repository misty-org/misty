export function globalMistyError(error: unknown): string {
  const message = error instanceof Error ? error.message : typeof error === "string" ? error : "";
  return message.trim().slice(0, 600) || "Misty could not complete that request.";
}
