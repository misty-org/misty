declare global {
  interface Window {
    __mistyShell?: string;
  }
}

export function isMobileApp(): boolean {
  return typeof window !== "undefined" && window.__mistyShell === "mobile";
}
