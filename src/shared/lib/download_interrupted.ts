const reasonText = (reason: unknown) =>
  reason instanceof Error ? reason.message : typeof reason === "string" ? reason : "";

export const downloadPaused = (reason: unknown) => reasonText(reason) === "The download is paused.";

export const downloadStopped = (reason: unknown) =>
  reasonText(reason) === "The download was stopped.";
