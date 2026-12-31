import { notify } from "@misty-ui/desktop";

export const failed = (fallback: string) => (error: unknown) =>
  notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
