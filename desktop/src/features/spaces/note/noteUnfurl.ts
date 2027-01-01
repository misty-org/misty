import type { Preview } from "@features/spaces/note/noteEditor";
import { loadLinkPreview } from "@features/files/access";

export async function unfurlNoteLink(url: string): Promise<Preview | null> {
  if (!/^https?:\/\//i.test(url) || url.length > 2048) return null;
  const found = await loadLinkPreview(url);
  if (!found) return null;
  return {
    title: found.title,
    description: found.description,
    siteName: found.siteName,
    image: "",
  };
}
