import { useOpenWebPage, readOpenWebPage } from "@/features/browser";
import { useOpenFilesPlace, readOpenFilesPlace } from "@/features/file-manager/open_place";
import type { OpenPage } from "@misty/work/runs/open_page";
import { useKeptPages } from "./page_agents_store";
import type { AgentsPage } from "./page_workspace";

/** What the page shows now, in a few words, so the person sees what their agent is told. */
export function usePageLabel(page: AgentsPage): string {
  const web = useOpenWebPage();
  const files = useOpenFilesPlace();
  return page === "browser" ? web : files;
}

/** What goes with a message: where the person is and what they see there, as it is right now. */
export async function readPage(page: AgentsPage): Promise<OpenPage | undefined> {
  if (useKeptPages.getState()[page]) return undefined;
  return page === "browser" ? readOpenWebPage() : readOpenFilesPlace();
}
