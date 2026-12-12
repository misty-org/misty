export async function readBundledAsset(href: string): Promise<ArrayBuffer | null> {
  const url = new URL(href, document.baseURI);
  if (url.origin !== new URL(document.baseURI).origin) return null;
  try {
    const response = await fetch(url);
    return response.ok ? await response.arrayBuffer() : null;
  } catch {
    return null;
  }
}

export function readLocal(src: string, signal: AbortSignal): Promise<Response> {
  return fetch(src, { signal, credentials: "same-origin" });
}
