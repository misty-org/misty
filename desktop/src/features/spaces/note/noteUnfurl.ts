import type { Preview } from "@features/spaces/note/noteEditor";
import { loadLinkPreviewSafe } from "@shared/lib/linkPreviewPort";

export async function unfurlNoteLink(url: string): Promise<Preview | null> {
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
