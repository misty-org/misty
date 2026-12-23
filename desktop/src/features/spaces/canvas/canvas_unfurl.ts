import type { Preview } from "@misty/ui/canvas";
import { loadLinkPreviewSafe } from "@/shared/lib/link_preview_port";

export async function unfurlCanvasLink(url: string): Promise<Preview | null> {
  if (!/^https?:\/\//i.test(url) || url.length > 2048) return null;
  const found = await loadLinkPreviewSafe(url);
  if (!found) return null;
  return {
    title: found.title,
    description: found.description,
    siteName: found.siteName,
    image: "",
  };
}
