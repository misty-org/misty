import type { CodeTold } from "./bridge";

const web = window as typeof window & { ReactNativeWebView?: { postMessage(message: string): void } };

export const tell = (told: CodeTold) => web.ReactNativeWebView?.postMessage(JSON.stringify(told));

export const trouble = (error: unknown) =>
  tell({ type: "trouble", problem: error instanceof Error && error.message ? error.message : "That didn't work. Try again." });
