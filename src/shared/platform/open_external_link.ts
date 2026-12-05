import { openUrl } from "@tauri-apps/plugin-opener";
let openInMistyBrowser: ((url: string) => void | Promise<void>) | null = null;
export function configureMistyBrowserLinkOpener(
  opener: ((url: string) => void | Promise<void>) | null,
): void {
  openInMistyBrowser = opener;
}
let openInMistyFiles: ((path: string) => void | Promise<void>) | null = null;
export function configureMistyFileLinkOpener(
  opener: ((path: string) => void | Promise<void>) | null,
): void {
  openInMistyFiles = opener;
}
export async function openFileLink(url: string): Promise<void> {
  await showInMistyFiles(localPathOfFileUrl(url));
}
export async function showInMistyFiles(path: string): Promise<void> {
  if (!path || !openInMistyFiles) return;
  await openInMistyFiles(path);
}
export function localPathOfFileUrl(url: string): string {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return "";
  }
  if (parsed.protocol !== "file:") return "";
  const path = decodeURIComponent(parsed.pathname);
  return /^\/[a-z]:\//i.test(path) ? path.slice(1) : path;
}
export async function openExternalLink(url: string): Promise<void> {
  if (/^file:/i.test(url.trim())) return openFileLink(url.trim());
  const href = normalizeExternalUrl(url);
  if (!href) return;
  if (!isWebUrl(href)) {
    await openSystemExternalLink(href);
    return;
  }
  if (openInMistyBrowser) {
    await openInMistyBrowser(href);
    return;
  }
  throw new Error("Misty Browser is not ready. Try opening the link again.");
}
export async function openSystemExternalLink(url: string): Promise<void> {
  const href = normalizeExternalUrl(url);
  if (!href) return;

  if (isWebUrl(href)) return openExternalLink(href);
  await openNativeUrl(href);
}
export function installExternalLinkRouting(root: Document = document): () => void {
  const handleClick = (event: MouseEvent) => {
    if (event.defaultPrevented || ![0, 1].includes(event.button)) return;
    const element =
      event.target instanceof Element
        ? event.target
        : event.target instanceof Node
          ? event.target.parentElement
          : null;
    const anchor = element?.closest<HTMLAnchorElement>("a[href]");
    if (!anchor || anchor.hasAttribute("download")) {
      return;
    }
    const rawHref = anchor.getAttribute("href")?.trim() ?? "";
    if (/^file:/i.test(rawHref)) {
      event.preventDefault();
      void openFileLink(rawHref);
      return;
    }
    if (!/^(?:https?:|mailto:|\/\/)/i.test(rawHref)) {
      if (!isShellUrl(anchor.href)) event.preventDefault();
      return;
    }
    event.preventDefault();
    void openExternalLink(anchor.href);
  };
  root.addEventListener("click", handleClick);
  root.addEventListener("auxclick", handleClick);
  return () => {
    root.removeEventListener("click", handleClick);
    root.removeEventListener("auxclick", handleClick);
  };
}
function isShellUrl(href: string): boolean {
  try {
    return new URL(href, window.location.href).origin === window.location.origin;
  } catch {
    return false;
  }
}
function isWebUrl(url: string): boolean {
  return url.startsWith("https://") || url.startsWith("http://");
}
export function normalizeExternalUrl(value: string): string {
  const href = value.trim();
  if (!href) return "";
  if (href.length > 4096) throw new Error("External URL is too long.");
  let parsed: URL;
  try {
    parsed = new URL(href);
  } catch {
    throw new Error("External URL is invalid.");
  }
  if (!["https:", "http:", "mailto:"].includes(parsed.protocol)) {
    throw new Error("External URL protocol is not allowed.");
  }
  if (
    (parsed.protocol === "https:" || parsed.protocol === "http:") &&
    (parsed.username || parsed.password)
  ) {
    throw new Error("External URLs cannot contain credentials.");
  }
  return href;
}
async function openNativeUrl(url: string): Promise<void> {
  await openUrl(url);
}
