import { useSyncExternalStore } from "react";

function observeDocumentTheme(changed: () => void) {
  if (typeof document === "undefined") return () => {};
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}

function readDocumentTheme(): "light" | "dark" {
  if (typeof document === "undefined") return "dark";
  return document.documentElement.dataset.theme === "light" ? "light" : "dark";
}

export function useDocumentTheme(): "light" | "dark" {
  return useSyncExternalStore<"light" | "dark">(
    observeDocumentTheme,
    readDocumentTheme,
    () => "dark",
  );
}
